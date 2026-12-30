// Notifications. What is due is planned on the device itself, so that also works
// without a connection. What others do comes from the server, see `PushReceiver`
// and `SyncWorker`.

package com.timvisee.wobbo.notify

import android.Manifest
import android.annotation.SuppressLint
import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import com.timvisee.wobbo.App
import com.timvisee.wobbo.MainActivity
import com.timvisee.wobbo.R
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.data.Space
import com.timvisee.wobbo.data.State
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.Serializable

private const val MINUTE = 60_000L
/** Catch up after the device was off, but not on what is long gone. */
private const val LATE_MS = 12 * 60 * MINUTE
const val LATER_MS = 60 * MINUTE

/** Something to tell, see `Message` in `src/notify.rs`. */
@Serializable
data class Push(val title: String, val body: String = "", val task: String? = null, val due: String? = null, val page: String? = null, val tag: String? = null)

/** When to remind of what. */
data class Reminder(val at: Long, val task: Task?)

/** Who has to be reminded of which tasks, and of what the day brings. Between two times. */
fun remindersBetween(state: State, from: Long, until: Long, withOverview: Boolean): List<Reminder> = buildList {
    val settings = state.settings
    if (settings.notifyDue) {
        for (task in state.available) {
            if (task.dueDate == null || task.dueTime == null || isForOther(task, state.me)) continue
            val at = reminderAt(task.dueDate, task.dueTime, settings.notifyBefore)
            if (at in from..until) add(Reminder(at, task))
        }
    }
    if (withOverview && settings.notifyOverview) {
        var day = localDate(from)
        while (day <= localDate(until)) {
            val at = reminderAt(day, settings.notifyOverviewAt, 0)
            if (at in from..until) add(Reminder(at, null))
            day = addDays(day, 1)
        }
    }
}.sortedBy { it.at }

/** What to say about the day, if there is anything. */
fun overview(state: State): Push? {
    val mine = state.available.filter { !isForOther(it, state.me) && it.dueDate != null && !it.isFlexible }
    val today = mine.filter { it.dueDate == state.today }.sortedWith(byDate)
    val overdue = mine.count { it.dueDate!! < state.today }
    if (today.isEmpty() && overdue == 0) return null
    val title = listOfNotNull(plural(today.size, "task").takeIf { today.isNotEmpty() }?.plus(" today"), "$overdue overdue".takeIf { overdue > 0 }).joinToString(", ")
    return Push(title, today.take(5).joinToString("\n") { it.content } + if (today.size > 5) "\nand ${today.size - 5} more" else "", page = "/today", tag = "overview")
}

class Notifier(private val app: App) {
    private val manager = NotificationManagerCompat.from(app)
    private val alarms = app.getSystemService(AlarmManager::class.java)
    val prefs = app.getSharedPreferences("notifications", Context.MODE_PRIVATE)

    init {
        val channels = listOf(
            NotificationChannel(DUE, "Reminders", NotificationManager.IMPORTANCE_HIGH).apply { description = "Tasks with a time" },
            NotificationChannel(OTHERS, "From others", NotificationManager.IMPORTANCE_DEFAULT).apply { description = "Assigned tasks, turns and comments" },
            NotificationChannel(DAY, "Start of the day", NotificationManager.IMPORTANCE_DEFAULT).apply { description = "What is due today" },
        )
        manager.createNotificationChannels(channels)
    }

    /** Whether someone wants notifications for an account on this device. */
    fun isOn(accountId: String) = prefs.getBoolean("on $accountId", false)
    fun setOn(accountId: String, on: Boolean) {
        prefs.edit { putBoolean("on $accountId", on) }
        planSoon()
    }

    val isAllowed get() = manager.areNotificationsEnabled()

    /** Whether the server sends them here, also when the app is closed. */
    fun isPushed(accountId: String) = prefs.getBoolean("pushed $accountId", false)
    fun setPushed(accountId: String, pushed: Boolean) = prefs.edit { putBoolean("pushed $accountId", pushed) }

    fun forget(accountId: String) {
        PushReceiver.stop(app, accountId)
        prefs.edit { for (name in listOf("pushed", "seen", "later")) remove("$name $accountId") }
        // Whoever signs in next shouldn't see these.
        for (shown in manager.activeNotifications) if (shown.tag?.startsWith("$accountId ") == true) manager.cancel(shown.tag, shown.id)
        planSoon()
    }

    // Reminders. Only the next one is planned, which plans the one after it.

    private var planning: Job? = null
    private val mutex = Mutex()

    fun planSoon(@Suppress("UNUSED_PARAMETER") space: Space? = null) {
        synchronized(this) {
            if (planning?.isActive == true) return
            planning = app.scope.launch {
                delay(1500)
                synchronized(this@Notifier) { planning = null }
                remind()
            }
        }
    }

    /** Tell about everything that is due since the last time, and wait for the next. */
    suspend fun remind(now: Long = System.currentTimeMillis()) = mutex.withLock {
        app.accounts.start()
        val last = prefs.getLong("reminded", now).coerceIn(now - LATE_MS, now)
        var next = Long.MAX_VALUE
        for (account in app.accounts.all.value.orEmpty()) {
            if (account.session == null || !isOn(account.id)) continue
            val space = app.accounts.space(account.id) ?: continue
            space.updateToday()
            val state = space.state.value
            val withOverview = !isPushed(account.id)
            for (reminder in remindersBetween(state, last + 1, now, withOverview)) {
                if (reminder.task != null) remind(account.id, state, reminder.task) else overview(state)?.let { show(account.id, it) }
            }
            remindersBetween(state, now + 1, now + 25 * 60 * MINUTE, withOverview).firstOrNull()?.let { next = minOf(next, it.at) }
            // Those that someone asked to be reminded of again.
            val later = later(account.id)
            for ((id, at) in later) if (at <= now) state.task(id)?.takeIf { !it.isDone && it.dueTime != null }?.let { remind(account.id, state, it, again = true) }
            val left = later.filterValues { it > now }
            if (left.size != later.size) setLater(account.id, left)
            left.values.minOrNull()?.let { next = minOf(next, it) }
        }
        prefs.edit { putLong("reminded", now) }
        // Another look every day keeps this going when nothing else does.
        plan(if (next == Long.MAX_VALUE) now + 24 * 60 * MINUTE else next, exact = next != Long.MAX_VALUE)
    }

    private fun remind(accountId: String, state: State, task: Task, again: Boolean = false) {
        val due = "${task.dueDate}T${task.dueTime}"
        // The server may have been first.
        if (!again && !firstTime("$accountId ${task.id} $due")) return
        show(accountId, Push(task.content, describeDue(task.dueDate!!, task.dueTime!!, state.today), task.id, due, tag = task.id))
    }

    private fun firstTime(key: String): Boolean = synchronized(this) {
        val known = prefs.getString("told", "").orEmpty().split('\n')
        if (key in known) return false
        prefs.edit { putString("told", (known + key).takeLast(200).joinToString("\n")) }
        true
    }

    private fun later(accountId: String): Map<String, Long> =
        prefs.getString("later $accountId", "").orEmpty().split('\n').mapNotNull { line -> line.split(' ').takeIf { it.size == 2 }?.let { it[0] to it[1].toLong() } }.toMap()
    private fun setLater(accountId: String, later: Map<String, Long>) = prefs.edit { putString("later $accountId", later.entries.joinToString("\n") { "${it.key} ${it.value}" }) }

    /** Remind again in an hour. */
    suspend fun remindLater(accountId: String, taskId: String) {
        mutex.withLock { setLater(accountId, later(accountId) + (taskId to System.currentTimeMillis() + LATER_MS)) }
        remind()
    }

    @SuppressLint("MissingPermission")
    private fun plan(at: Long, exact: Boolean) {
        val intent = PendingIntent.getBroadcast(app, 0, Intent(app, AlarmReceiver::class.java), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        if (exact && (Build.VERSION.SDK_INT < 31 || alarms.canScheduleExactAlarms())) alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent)
        else alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent)
    }

    // Showing them.

    /** Something that the server sent. */
    fun receive(accountId: String, push: Push) {
        if (push.due != null && !firstTime("$accountId ${push.task} ${push.due}")) return
        show(accountId, push)
    }

    private fun intentFor(accountId: String, page: String) =
        Intent(app, MainActivity::class.java).setAction(MainActivity.OPEN).setData(Uri.fromParts("account", accountId, page)).putExtra("account", accountId).putExtra("page", page)

    fun show(accountId: String, push: Push) {
        if (ContextCompat.checkSelfPermission(app, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED && Build.VERSION.SDK_INT >= 33) return
        val page = push.task?.let { "/task/$it" } ?: push.page ?: "/today"
        val tag = "$accountId ${push.tag ?: push.task ?: "message"}"
        val open = PendingIntent.getActivity(app, 0, intentFor(accountId, page), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val notification = NotificationCompat.Builder(app, if (push.due != null) DUE else if (push.tag == "overview") DAY else OTHERS)
            .setSmallIcon(R.drawable.notification).setColor(0xFFFF7E67.toInt())
            .setContentTitle(push.title).setContentText(push.body).setStyle(NotificationCompat.BigTextStyle().bigText(push.body))
            .setContentIntent(open).setAutoCancel(true).setCategory(if (push.due != null) NotificationCompat.CATEGORY_REMINDER else NotificationCompat.CATEGORY_SOCIAL)
            // Names of tasks are nobody else's business.
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
        val accounts = app.accounts.all.value.orEmpty()
        if (accounts.size > 1) notification.setSubText(accounts.find { it.id == accountId }?.let { account -> if (accounts.count { it.server == account.server } > 1) account.email else Uri.parse(account.server).host })
        if (push.due != null && push.task != null) {
            for ((action, title) in listOf("done" to "Done", "later" to "In an hour")) {
                val intent = Intent(app, ActionReceiver::class.java).setAction(action).setData(Uri.fromParts("task", accountId, push.task))
                    .putExtra("account", accountId).putExtra("task", push.task).putExtra("due", push.due).putExtra("tag", tag)
                notification.addAction(0, title, PendingIntent.getBroadcast(app, 0, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE))
            }
        }
        manager.notify(tag, ID, notification.build())
    }

    fun hide(tag: String) = manager.cancel(tag, ID)

    companion object {
        private const val ID = 1
        const val DUE = "due"
        const val OTHERS = "others"
        const val DAY = "day"
    }
}
