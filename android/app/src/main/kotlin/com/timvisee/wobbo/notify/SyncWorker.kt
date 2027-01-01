package com.timvisee.wobbo.notify

import android.content.Context
import androidx.core.content.edit
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.timvisee.wobbo.app
import com.timvisee.wobbo.core.Notice
import com.timvisee.wobbo.core.NoticePage
import com.timvisee.wobbo.core.PROBLEMS
import com.timvisee.wobbo.core.describeNotice
import com.timvisee.wobbo.core.titleOf
import com.timvisee.wobbo.data.ApiError
import com.timvisee.wobbo.data.Space
import java.util.concurrent.TimeUnit

/** Keeps up with the servers while the app is closed, as far as the system lets us. */
class SyncWorker(context: Context, parameters: WorkerParameters) : CoroutineWorker(context, parameters) {
    override suspend fun doWork(): Result {
        val app = applicationContext.app
        app.accounts.start()
        var waiting = false
        for (account in app.accounts.all.value.orEmpty()) {
            val space = app.accounts.space(account.id) ?: continue
            if (space.account.session == null) continue
            space.synchronize()
            space.settle()
            val connection = space.connection.value
            waiting = waiting || (connection.waiting > 0 && connection.stuck == null)
            if (connection.online && app.notifier.isOn(account.id)) lookForNotices(space)
        }
        app.notifier.remind()
        return if (waiting && runAttemptCount < 5) Result.retry() else Result.success()
    }

    /** For who doesn't get them from the server right away. */
    private suspend fun lookForNotices(space: Space) {
        val notifier = applicationContext.app.notifier
        val key = "seen ${space.id}"
        // Starts over once it stops, as those were shown already.
        if (notifier.isPushed(space.id)) return notifier.prefs.edit { remove(key) }
        val seen = notifier.prefs.getString(key, null)
        val state = space.state.value
        // Nothing to ask for most of the time.
        if (seen != null && state.data.unread.isEmpty()) return
        val items = try {
            space.api.get("/notices", NoticePage.serializer()).items
        } catch (error: ApiError) {
            return
        }
        notifier.prefs.edit { putString(key, items.firstOrNull()?.id ?: seen ?: "") }
        // The first time only finds out where to start.
        if (seen == null) return
        for (notice in newNotices(items, seen, state.settings.notifyAssigned, state.settings.notifyComments).asReversed()) {
            notifier.show(space.id, Push(titleOf(notice), describeNotice(notice, state.today), notice.taskId, page = PROBLEMS[notice.kind] ?: "/project/${notice.projectId}", tag = notice.id, kind = notice.kind))
        }
    }

    companion object {
        private val connected = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

        fun schedule(context: Context) {
            val work = PeriodicWorkRequestBuilder<SyncWorker>(15, TimeUnit.MINUTES).setConstraints(connected).build()
            WorkManager.getInstance(context).enqueueUniquePeriodicWork("sync", ExistingPeriodicWorkPolicy.KEEP, work)
        }

        /** Send changes once there is a connection. */
        fun send(context: Context) {
            val work = OneTimeWorkRequestBuilder<SyncWorker>().setConstraints(connected).setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS).build()
            WorkManager.getInstance(context).enqueueUniqueWork("send", ExistingWorkPolicy.REPLACE, work)
        }
    }
}

/** Those to tell about, the latest first. Their IDs start with the time. */
fun newNotices(items: List<Notice>, seen: String, assigned: Boolean, comments: Boolean): List<Notice> =
    items.filter { it.id > seen && it.readAt == null && (it.kind in PROBLEMS || if (it.kind == "comment") comments else it.kind != "due" && assigned) }.take(5)
