package com.dubba.ai.usage.tracker

import android.content.Context
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import java.util.concurrent.TimeUnit

/**
 * Refreshes the accounts while the app is closed. WorkManager starts this about once per refresh
 * interval (at least 15 minutes, its minimum) when the phone has a network, and Doze may stretch
 * that. Rust sets the schedule, and cancels it when there is no account to refresh. The work
 * is done by the Rust backend (`background_refresh.rs`), so sign-in tokens, usage
 * normalization and history readings go through the same code as a refresh in the app.
 * Rust refreshes only the accounts that are due by the refresh interval chosen in Settings, and
 * returns the alerts that fired for this class to post.
 *
 * It never reports failure: a periodic job runs again on schedule either way, and a
 * failed run only leaves the accounts as they were.
 */
class BackgroundRefreshWorker(context: Context, params: WorkerParameters) : Worker(context, params) {
  override fun doWork(): Result {
    try {
      val alerts = nativeRefresh(CredentialVault, applicationContext.dataDir.absolutePath)
      var index = 0
      while (index + 1 < alerts.size) {
        AlertNotifications.post(applicationContext, alerts[index], alerts[index + 1])
        index += 2
      }
    } catch (e: Throwable) {
      android.util.Log.w(TAG, "Background refresh failed: ${e.message}")
    }
    return Result.success()
  }

  companion object {
    private const val TAG = "AIUsageBackground"
    private const val UNIQUE_NAME = "background-usage-refresh"
    /** A run may come this much before its period ends (`BACKGROUND_DUE_SLACK` in Rust allows for it). */
    private const val FLEX_MINUTES = 5L

    init {
      try {
        System.loadLibrary("ai_usage_tracker_lib")
      } catch (e: Throwable) {
        android.util.Log.w(TAG, "loadLibrary failed: ${e.message}")
      }
    }

    /**
     * Refreshes through the Rust backend and returns the alerts that fired as a flat
     * `[title, body, title, body, ...]` array. `vault` lets Rust reach the Keystore when
     * no activity exists; `dataDir` is the folder the app stores its data in.
     */
    @JvmStatic
    private external fun nativeRefresh(vault: CredentialVault, dataDir: String): Array<String>

    /**
     * Runs the job every [periodMinutes], or never when that is 0. UPDATE changes the period of an
     * existing job and otherwise leaves it alone, so calling this on every launch does not push
     * the next run back. Throws when WorkManager refuses; Rust logs it and tries again.
     */
    fun schedule(context: Context, periodMinutes: Int) {
      val manager = WorkManager.getInstance(context.applicationContext)
      if (periodMinutes <= 0) {
        manager.cancelUniqueWork(UNIQUE_NAME)
        return
      }
      val request = PeriodicWorkRequestBuilder<BackgroundRefreshWorker>(
        periodMinutes.toLong(), TimeUnit.MINUTES,
        FLEX_MINUTES, TimeUnit.MINUTES,
      )
        .setConstraints(
          Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()
        )
        .build()
      manager.enqueueUniquePeriodicWork(UNIQUE_NAME, ExistingPeriodicWorkPolicy.UPDATE, request)
    }
  }
}
