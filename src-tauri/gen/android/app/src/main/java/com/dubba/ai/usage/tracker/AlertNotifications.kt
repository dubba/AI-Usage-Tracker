package com.dubba.ai.usage.tracker

import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.app.NotificationCompat
import java.util.concurrent.atomic.AtomicInteger

/**
 * Posts a usage alert on the "default" channel that `UpdateNotifications.createChannels` creates at launch. Used by the
 * activity (alerts raised while the app is open) and by `BackgroundRefreshWorker` (alerts
 * raised while it is closed), so both look the same.
 */
object AlertNotifications {
  private const val CHANNEL_ID = "default"
  private val nextId = AtomicInteger((System.currentTimeMillis() and 0x7fffffff).toInt())

  /** Generates a strictly increasing positive notification ID across bursts. */
  fun nextNotificationId(): Int {
    val id = nextId.incrementAndGet() and 0x7fffffff
    return if (id == 0) 1 else id
  }

  /** Whether Android shows alerts: the app may post notifications and the alerts channel is on. */
  fun allowed(context: Context): Boolean {
    val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    return manager.areNotificationsEnabled() && !channelIsOff(manager)
  }

  /** Below Android 8 there are no channels; a channel that does not exist yet is not off. */
  private fun channelIsOff(manager: NotificationManager): Boolean =
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
      manager.getNotificationChannel(CHANNEL_ID)?.importance == NotificationManager.IMPORTANCE_NONE

  /** The settings page with the switch that is off: the channel's, or the app's notifications. */
  fun openSettings(context: Context) {
    val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    val intent = when {
      Build.VERSION.SDK_INT < Build.VERSION_CODES.O ->
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS)
          .setData(Uri.fromParts("package", context.packageName, null))
      manager.areNotificationsEnabled() && channelIsOff(manager) ->
        Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
          .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
          .putExtra(Settings.EXTRA_CHANNEL_ID, CHANNEL_ID)
      else ->
        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
          .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
    }
    context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
  }

  /** The body stays fully readable when the notification is expanded. Never throws. */
  fun post(context: Context, title: String, body: String) {
    try {
      val launch = context.packageManager.getLaunchIntentForPackage(context.packageName)
        ?: Intent(context, MainActivity::class.java).apply {
          action = Intent.ACTION_MAIN
          addCategory(Intent.CATEGORY_LAUNCHER)
        }
      launch.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
      val notificationId = nextNotificationId()
      val notification = NotificationCompat.Builder(context, CHANNEL_ID)
        .setSmallIcon(context.applicationInfo.icon)
        .setContentTitle(title)
        .setContentText(body)
        .setStyle(NotificationCompat.BigTextStyle().bigText(body))
        .setPriority(NotificationCompat.PRIORITY_HIGH)
        .setAutoCancel(true)
        .setContentIntent(
          PendingIntent.getActivity(
            context,
            notificationId,
            launch,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
          )
        )
        .build()
      val manager = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
      manager.notify(notificationId, notification)
    } catch (e: Throwable) {
      android.util.Log.w("AIUsageAlerts", "Posting the alert failed: ${e.message}")
    }
  }
}
