// Notifications. What is due is planned on the device itself, so that also works
// without a connection. What others do comes from the server, see `PushReceiver`
// and `SyncWorker`.

package com.timvisee.wobbo.notify

import androidx.core.app.RemoteInput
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
import android.os.Bundle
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
data class Push(val title: String, val body: String = "", val task: String? = null, val due: String? = null, val page: String? = null, val tag: String? = null, val kind: String? = null)

/** When to remind of what. */
data class Reminder(val at: Long, val task: Task?)

/** Who has to be reminded of which tasks, and of what the day brings. Between two times. */
fun remindersBetween(state: State, from: Long, until: Long, withOverview: Boolean): List<Reminder> = buildList {
    val settings = state.settings
    if (settings.notifyDue) {
        for (task in state.available) {
            if (task.dueDate == null || task.dueTime == null || isForOther(task, state.me)) continue
            // Also at the time itself, for what was planned too late for the one before. It's told only once.
            for (before in setOf(settings.notifyBefore, 0)) {
                val at = reminderAt(task.dueDate, task.dueTime, before)
                if (at in from..until) add(Reminder(at, task))
            }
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
    return Push(title, today.take(5).joinToString("\n") { it.name } + if (today.size > 5) "\nand ${today.size - 5} more" else "", page = "/today", tag = "overview")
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
        prefs.edit { for (name in listOf("pushed", "seen", "later", "open", "news")) remove("$name $accountId") }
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
            hideDone(account.id, state)
            val withOverview = !isPushed(account.id)
            for (reminder in remindersBetween(state, last + 1, now, withOverview)) {
                if (reminder.task != null) remind(account.id, state, reminder.task) else overview(state)?.let { show(account.id, it) }
            }
            remindersBetween(state, now + 1, now + 25 * 60 * MINUTE, withOverview).firstOrNull()?.let { next = minOf(next, it.at) }
            // Those that someone asked to be reminded of again.
            val later = later(account.id)
            // Not when it's done since and comes back another day, or is for someone else now.
            for ((id, again) in later) if (again.at <= now) {
                state.available.find { it.id == id && it.dueTime != null && !isForOther(it, state.me) && (again.due == null || again.due == it.due) }?.let { remind(account.id, state, it, again = true) }
            }
            val left = later.filterValues { it.at > now }
            if (left.size != later.size) setLater(account.id, left)
            left.values.minOfOrNull { it.at }?.let { next = minOf(next, it) }
        }
        prefs.edit { putLong("reminded", now) }
        // Another look every day keeps this going when nothing else does.
        plan(if (next == Long.MAX_VALUE) now + 24 * 60 * MINUTE else next, exact = next != Long.MAX_VALUE)
    }

    private fun remind(accountId: String, state: State, task: Task, again: Boolean = false) {
        val due = task.due
        // The server may have been first.
        if (!again && !firstTime("$accountId ${task.id} $due")) return
        show(accountId, Push(task.name, describeDue(task.dueDate!!, task.dueTime!!, state.today), task.id, due, tag = task.id), known = true)
    }

    private val Task.due get() = "${dueDate}T$dueTime"

    /** What was done in the app or by someone else needs no attention anymore. */
    private fun hideDone(accountId: String, state: State) {
        // Those of the server that got here since, as the app can be closed meanwhile.
        val before = prefs.getStringSet("open $accountId", null).orEmpty()
        val open = HashSet<String>()
        for (shown in manager.activeNotifications) {
            val tag = shown.tag ?: continue
            if (shown.notification.channelId != DUE || !tag.startsWith("$accountId ")) continue
            // One that the server told about may not be here yet.
            val task = state.task(tag.substringAfter(' '))
            val due = shown.notification.extras.getString("due")
            // A repeating one moves on to its next time.
            val movedOn = due != null && task?.dueDate != null && "${task.dueDate}T${task.dueTime ?: "24:00"}" > due
            if (task?.isDone == false && !movedOn) open += tag
            else if (task != null || tag in before || shown.notification.extras.getBoolean("known")) hide(tag)
        }
        if (open != before) prefs.edit { putStringSet("open $accountId", open) }
        // What was read elsewhere. One that got here before the app knows that it's unread stays.
        val told = prefs.getStringSet("news $accountId", null).orEmpty()
        val news = HashSet<String>()
        for (shown in manager.activeNotifications) {
            val tag = shown.tag ?: continue
            if (shown.notification.channelId != OTHERS || !tag.startsWith("$accountId ")) continue
            val task = shown.notification.extras.getString("task") ?: continue
            if (task in state.data.unread) news += tag else if (tag in told) hide(tag)
        }
        if (news != told) prefs.edit { putStringSet("news $accountId", news) }
    }

    private fun firstTime(key: String): Boolean = synchronized(this) {
        val known = prefs.getString("told", "").orEmpty().split('\n')
        if (key in known) return false
        prefs.edit { putString("told", (known + key).takeLast(200).joinToString("\n")) }
        true
    }

    /** When to remind again, and of which time that it was due. */
    private class Again(val at: Long, val due: String?)
    private fun later(accountId: String): Map<String, Again> =
        prefs.getString("later $accountId", "").orEmpty().split('\n').mapNotNull { line -> line.split(' ').takeIf { it.size >= 2 }?.let { it[0] to Again(it[1].toLong(), it.getOrNull(2)) } }.toMap()
    private fun setLater(accountId: String, later: Map<String, Again>) = prefs.edit { putString("later $accountId", later.entries.joinToString("\n") { (id, again) -> listOfNotNull(id, again.at, again.due).joinToString(" ") }) }

    /** Remind again in an hour. */
    suspend fun remindLater(accountId: String, taskId: String, due: String?) {
        mutex.withLock { setLater(accountId, later(accountId) + (taskId to Again(System.currentTimeMillis() + LATER_MS, due))) }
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

    fun show(accountId: String, push: Push, /** Whether the task is on this device. */ known: Boolean = false) {
        if (ContextCompat.checkSelfPermission(app, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED && Build.VERSION.SDK_INT >= 33) return
        val page = push.task?.let { "/task/$it" } ?: push.page ?: "/today"
        val tag = "$accountId ${push.tag ?: push.task ?: "message"}"
        val open = PendingIntent.getActivity(app, 0, intentFor(accountId, page), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val notification = NotificationCompat.Builder(app, if (push.due != null) DUE else if (push.tag == "overview") DAY else OTHERS)
            .setSmallIcon(R.drawable.notification).setColor(0xFFFFA566.toInt())
            .setContentTitle(push.title).setContentText(push.body).setStyle(NotificationCompat.BigTextStyle().bigText(push.body))
            .setContentIntent(open).setAutoCancel(true).setCategory(if (push.due != null) NotificationCompat.CATEGORY_REMINDER else NotificationCompat.CATEGORY_SOCIAL)
            // Names of tasks are nobody else's business.
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .addExtras(Bundle().apply { putString("due", push.due); putBoolean("known", known); putString("task", push.task) })
        val accounts = app.accounts.all.value.orEmpty()
        if (accounts.size > 1) notification.setSubText(accounts.find { it.id == accountId }?.let { account -> if (accounts.count { it.server == account.server } > 1) account.email else Uri.parse(account.server).host })
        if (push.due != null && push.task != null) {
            for ((action, title) in listOf("done" to "Done", "later" to "In an hour")) {
                val intent = Intent(app, ActionReceiver::class.java).setAction(action).setData(Uri.fromParts("task", accountId, push.task))
                    .putExtra("account", accountId).putExtra("task", push.task).putExtra("due", push.due).putExtra("tag", tag).putExtra("title", push.title)
                notification.addAction(0, title, PendingIntent.getBroadcast(app, 0, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE))
            }
        }
        if (push.kind == "comment" && push.task != null) {
            // Two comments on one task are two notifications, which Android only tells apart by this address.
            val intent = Intent(app, ActionReceiver::class.java).setAction("reply").setData(Uri.fromParts("task", accountId, "${push.task} $tag")).putExtra("account", accountId).putExtra("task", push.task).putExtra("tag", tag)
            // What is typed is added to it, so this one has to be mutable. It can only go to this app.
            val mutable = if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
            notification.addAction(
                NotificationCompat.Action.Builder(0, "Reply", PendingIntent.getBroadcast(app, 0, intent, PendingIntent.FLAG_UPDATE_CURRENT or mutable))
                    .addRemoteInput(RemoteInput.Builder(REPLY).setLabel("Comment").build()).setAllowGeneratedReplies(false).build(),
            )
        }
        manager.notify(tag, ID, notification.build())
    }

    /** In place of the one that was replied to, or Android goes on showing that it's busy. */
    @SuppressLint("MissingPermission")
    fun replied(accountId: String, taskId: String, tag: String, text: String, /** Nothing is left to do about it. */ brief: Boolean = false) {
        val open = PendingIntent.getActivity(app, 0, intentFor(accountId, "/task/$taskId"), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val notification = NotificationCompat.Builder(app, OTHERS).setSmallIcon(R.drawable.notification).setColor(0xFFFFA566.toInt())
            .setContentTitle(text).setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setContentIntent(open).setSilent(true).setAutoCancel(true)
        if (brief) notification.setTimeoutAfter(4000)
        manager.notify(tag, ID, notification.build())
    }

    fun hide(tag: String) = manager.cancel(tag, ID)

    companion object {
        private const val ID = 1
        /** What was typed in a notification. */
        const val REPLY = "reply"
        const val DUE = "due"
        const val OTHERS = "others"
        const val DAY = "day"
    }
}
