package com.dubba.ai.usage.tracker

import android.Manifest
import android.app.Activity
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.Settings
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException

/**
 * The Sync Devices transfer files (commands/pairing.rs, platform/android_files.rs): sharing the
 * one the app made through Android's share sheet (Quick Share, Messages, Drive, …), and reading
 * or writing the `content://` files the system open and save dialogs hand back. A file holds the
 * accounts encrypted with the link code, which never passes through here.
 */
internal class TransferFiles(
  private val activity: Activity,
  /**
   * Called when an app is chosen in the share sheet ([share]): Android says which (Quick Share,
   * Messages…), not whether the file went, so the sending screen moves on to the other device.
   */
  private val onShareChosen: () -> Unit,
) {
  private val chosenReceiver = object : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
      android.util.Log.i(LOG_TAG, "Share sheet target chosen for transfer file")
      onShareChosen()
    }
  }
  private var chosenReceiverRegistered = false

  /** A file tapped in another app (Quick Share's notification) that the app has not opened yet. */
  @Volatile private var tapped: Uri? = null

  /**
   * Keeps the file a VIEW intent points at (`AndroidManifest.xml`'s transfer file filter), for
   * Rust to take with [takeTapped] when Sync Devices is ready for it. Only `content://` and
   * `file://` addresses count: the sign-in link uses its own scheme. Rust checks the file's
   * header, so a file that only claims the type gets an error, not an import. A `file://` address
   * inside this app's own storage is refused: any app can send this intent, and it must not make
   * the app read (or, once used, delete) its own private files (N-16).
   * Returns whether a file was kept.
   */
  fun keepTapped(intent: Intent?): Boolean {
    if (intent?.action != Intent.ACTION_VIEW) return false
    val uri = intent.data ?: return false
    if (uri.scheme != "content" && uri.scheme != "file") return false
    if (uri.scheme == "file" && isInAppStorage(uri.path)) {
      android.util.Log.w(LOG_TAG, "Refused a file:// address inside the app's own storage")
      intent.data = null
      return false
    }
    tapped = uri
    // Handled: a later onNewIntent or recreation must not offer the same file again.
    intent.data = null
    return true
  }

  /**
   * Whether `path` is in one of this app's own folders, after resolving `..` and symbolic links
   * (`/data/data/<app>` is a link to `/data/user/0/<app>`). A path that cannot be resolved counts
   * as inside, so it is refused.
   */
  private fun isInAppStorage(path: String?): Boolean {
    if (path.isNullOrEmpty()) return true
    val target = try {
      File(path).canonicalPath
    } catch (_: IOException) {
      return true
    }
    val roots = listOfNotNull(
      activity.applicationInfo.dataDir?.let(::File),
      activity.createDeviceProtectedStorageContext().dataDir,
      activity.filesDir,
      activity.cacheDir,
      activity.getExternalFilesDir(null)?.parentFile,
      activity.externalCacheDir?.parentFile,
      activity.obbDir,
    )
    return roots.any { root ->
      val base = try {
        root.canonicalPath
      } catch (_: IOException) {
        return true
      }
      target == base || target.startsWith(base + File.separator)
    }
  }

  /**
   * Whether Android offers this app for a file of any type (`ReceivedFileActivity` in
   * `AndroidManifest.xml`): only while Sync Devices waits for a transfer file, which Quick Share
   * may save as a generic binary. Changing it does not restart the app.
   */
  fun offerForAnyFile(offered: Boolean) {
    val alias = ComponentName(activity, "${MainActivity::class.java.name.substringBeforeLast('.')}.ReceivedFileActivity")
    val wanted = if (offered) {
      PackageManager.COMPONENT_ENABLED_STATE_ENABLED
    } else {
      PackageManager.COMPONENT_ENABLED_STATE_DEFAULT
    }
    try {
      val packages = activity.packageManager
      if (packages.getComponentEnabledSetting(alias) == wanted) return
      packages.setComponentEnabledSetting(alias, wanted, PackageManager.DONT_KILL_APP)
    } catch (e: Throwable) {
      android.util.Log.w(LOG_TAG, "Offering the app for received files failed: ${e.javaClass.simpleName}")
    }
  }

  fun hasTapped(): Boolean = tapped != null

  /** The tapped file's address, once: a second call returns null until another file is tapped. */
  fun takeTapped(): String? {
    val uri = tapped ?: return null
    tapped = null
    return uri.toString()
  }

  /**
   * Deletes a tapped file that is used up (Rust passes back the address [takeTapped] gave). Best
   * effort: Quick Share saves into Downloads as itself, so most phones refuse an app that only got
   * read access, and the file stays (it opens only with its link code, which is used up).
   */
  fun delete(address: String) {
    val uri = Uri.parse(address)
    try {
      val resolver = activity.contentResolver
      val deleted = when {
        uri.scheme == "file" -> uri.path?.let { File(it).delete() } ?: false
        DocumentsContract.isDocumentUri(activity, uri) -> DocumentsContract.deleteDocument(resolver, uri)
        else -> resolver.delete(uri, null, null) > 0
      }
      if (!deleted) android.util.Log.i(LOG_TAG, "The opened transfer file was not deleted")
    } catch (e: Throwable) {
      android.util.Log.i(LOG_TAG, "Deleting the opened transfer file failed: ${e.javaClass.simpleName}")
    }
  }

  /**
   * Opens the share sheet for the file at `path`, which must be in the cache folder's
   * `transfer-files/` (the only transfer path `res/xml/file_paths.xml` lets the FileProvider serve).
   */
  fun share(path: String) {
    val file = File(path)
    if (!file.isFile || file.length() <= 0L) {
      android.util.Log.w(LOG_TAG, "Transfer file is missing or empty before opening share sheet")
      throw IOException("Transfer file is missing or empty")
    }
    val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
    val clip = ClipData(file.name, arrayOf(MIME_TYPE), ClipData.Item(uri))
    val send = Intent(Intent.ACTION_SEND).apply {
      type = MIME_TYPE
      putExtra(Intent.EXTRA_STREAM, uri)
      clipData = clip
      addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
    // The chooser sends this once an app is picked. It goes to this app only, and the chosen
    // app's name it could carry is not needed, so it stays immutable.
    val chosen = PendingIntent.getBroadcast(
      activity,
      SHARE_CHOSEN_REQUEST,
      Intent(SHARE_CHOSEN_ACTION).setPackage(activity.packageName),
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
    // Android 10+ ChooserActivity and Quick Share's background service rely on ClipData and
    // FLAG_GRANT_READ_URI_PERMISSION on the chooser itself, not only on the nested EXTRA_INTENT.
    val chooser = Intent.createChooser(send, "Send the transfer file", chosen.intentSender).apply {
      clipData = clip
      addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
    android.util.Log.i(LOG_TAG, "Opening share sheet for transfer file (${file.length()} bytes)")
    activity.runOnUiThread {
      if (!chosenReceiverRegistered) {
        ContextCompat.registerReceiver(
          activity,
          chosenReceiver,
          IntentFilter(SHARE_CHOSEN_ACTION),
          ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        chosenReceiverRegistered = true
      }
      activity.startActivity(chooser)
    }
  }

  /** Stops listening for share sheet choices (the activity is going away). */
  fun release() {
    if (!chosenReceiverRegistered) return
    try {
      activity.unregisterReceiver(chosenReceiver)
    } catch (e: IllegalArgumentException) {
      // Already gone.
    }
    chosenReceiverRegistered = false
  }

  /**
   * Reads a file the open dialog picked: at most `maxBytes + 1` bytes, so a larger file is
   * recognised (and refused by Rust) without reading all of it. Throws when it cannot be read.
   */
  fun read(uri: String, maxBytes: Int): ByteArray {
    val input = activity.contentResolver.openInputStream(Uri.parse(uri))
      ?: throw IOException("The file could not be opened")
    input.use { stream ->
      val out = ByteArrayOutputStream()
      val buffer = ByteArray(BUFFER_BYTES)
      var total = 0
      while (total <= maxBytes) {
        val read = stream.read(buffer, 0, minOf(buffer.size, maxBytes + 1 - total))
        if (read <= 0) break
        out.write(buffer, 0, read)
        total += read
      }
      return out.toByteArray()
    }
  }

  /** Writes `data` to a file the save dialog created, replacing what it held. Throws on failure. */
  fun write(uri: String, data: ByteArray) {
    val output = activity.contentResolver.openOutputStream(Uri.parse(uri), "wt")
      ?: throw IOException("The file could not be written")
    output.use { it.write(data) }
  }

  /**
   * Whether the app may read what Quick Share saves into Downloads, so Sync Devices can pick a
   * transfer file up by itself (pairing/incoming_files.rs): All files access from Android 11,
   * storage read before that.
   */
  fun hasDownloadsAccess(): Boolean =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      Environment.isExternalStorageManager()
    } else {
      ContextCompat.checkSelfPermission(activity, Manifest.permission.READ_EXTERNAL_STORAGE) ==
        PackageManager.PERMISSION_GRANTED
    }

  /** Asks for [hasDownloadsAccess]: the All files access page in Settings, or the permission prompt. */
  fun requestDownloadsAccess() {
    activity.runOnUiThread {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        val forThisApp = Intent(
          Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
          Uri.parse("package:${activity.packageName}"),
        )
        try {
          activity.startActivity(forThisApp)
        } catch (e: ActivityNotFoundException) {
          // Some phones only have the list of every app.
          activity.startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
        }
      } else {
        ActivityCompat.requestPermissions(
          activity,
          arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE),
          DOWNLOADS_PERMISSION_REQUEST,
        )
      }
    }
  }

  /** The shared Downloads folder Quick Share saves into. */
  fun downloadsDir(): String =
    Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS).absolutePath

  companion object {
    /**
     * The files' own type (the same in `AndroidManifest.xml`'s VIEW filter). Quick Share sends it
     * with the file; if the receiving phone keeps it (Samsung), tapping the file opens this app
     * and no other. Android has no extension registry, so `.aiutpair` alone gives it no type:
     * a file saved as a generic binary is offered to this app only while it waits for one
     * ([offerForAnyFile]).
     */
    const val MIME_TYPE = "application/vnd.aiut.pair"
    private const val BUFFER_BYTES = 64 * 1024
    /** Request code of the storage prompt before Android 11 (the result is read by polling). */
    private const val DOWNLOADS_PERMISSION_REQUEST = 4711
    /** The broadcast the share sheet sends this app once an app is chosen in it. */
    private const val SHARE_CHOSEN_ACTION = "com.dubba.ai.usage.tracker.TRANSFER_FILE_SHARE_CHOSEN"
    private const val SHARE_CHOSEN_REQUEST = 4712
  }
}
