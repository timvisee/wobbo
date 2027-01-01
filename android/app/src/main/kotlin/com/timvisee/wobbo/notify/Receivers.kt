package com.timvisee.wobbo.notify

import com.timvisee.wobbo.widget.Widgets
import com.timvisee.wobbo.core.Task
import androidx.core.app.RemoteInput
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.timvisee.wobbo.app
import com.timvisee.wobbo.data.Actions
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** The system gives a receiver about ten seconds. */
private const val MAX_MS = 9_000L
/** Leaves time to say that it didn't work. */
private const val SYNC_MS = 7_000L

fun BroadcastReceiver.run(context: Context, block: suspend () -> Unit) {
    val result = goAsync()
    context.app.scope.launch {
        try {
            withTimeoutOrNull(MAX_MS) { block() }
        } finally {
            result.finish()
        }
    }
}

/** Something is due. */
class AlarmReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = run(context) { context.app.notifier.remind() }
}

/** The system forgets alarms, or the clock says something else now. */
class RestartReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = run(context) {
        val app = context.app
        app.notifier.remind()
        // It can be another day.
        Widgets.update(app)
        if (intent.action != Intent.ACTION_TIMEZONE_CHANGED) return@run
        // The server sends reminders and emails at the time that it is here.
        for (account in app.accounts.all.value.orEmpty()) {
            if (account.session == null) continue
            val space = app.accounts.space(account.id) ?: continue
            Actions(space).shareTimezone()
            space.settle()
        }
        SyncWorker.send(app)
    }
}

/** What is chosen in a notification, without opening the app. */
class ActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = run(context) {
        val app = context.app
        val accountId = intent.getStringExtra("account") ?: return@run
        val taskId = intent.getStringExtra("task") ?: return@run
        if (intent.action == "reply") {
            val text = RemoteInput.getResultsFromIntent(intent)?.getCharSequence(Notifier.REPLY)?.toString()?.trim().orEmpty()
            val space = app.accounts.space(accountId) ?: return@run
            val tag = intent.getStringExtra("tag") ?: taskId
            if (text.isEmpty()) return@run app.notifier.replied(accountId, taskId, tag, "Nothing was typed")
            val problems = space.problems.value.map { it.id }.toSet()
            // It's kept until it can be sent, also for a task that isn't here yet.
            Actions(space).addComment(space.state.value.task(taskId) ?: Task(id = taskId, projectId = "", content = ""), text)
            space.settle()
            withTimeoutOrNull(SYNC_MS) { space.synchronize() }
            app.notifier.replied(
                accountId, taskId, tag,
                when {
                    space.problems.value.any { it.id !in problems && it.content == text } -> "Your comment couldn’t be added. Open Wobbo to see why."
                    space.account.session == null -> "Sign in to Wobbo again to send your comment"
                    space.isFull() -> "This device is full. Open Wobbo until your comment is sent."
                    space.connection.value.waiting > 0 -> "Your comment is sent once there is a connection"
                    else -> "Comment added"
                },
                brief = space.connection.value.waiting == 0 && space.problems.value.none { it.id !in problems },
            )
            SyncWorker.send(context)
            return@run
        }
        intent.getStringExtra("tag")?.let(app.notifier::hide)
        if (intent.action == "later") return@run app.notifier.remindLater(accountId, taskId, intent.getStringExtra("due"))
        val space = app.accounts.space(accountId) ?: return@run
        space.updateToday()
        val due = intent.getStringExtra("due")
        fun find() = space.state.value.task(taskId)?.takeIf { !it.isDone && "${it.dueDate}T${it.dueTime}" == due }
        var task = find()
        val loads = space.connection.value.loads
        if (task == null) {
            // The server can tell about something that isn't here yet.
            withTimeoutOrNull(SYNC_MS) { space.synchronize() }
            task = find()
        }
        if (task == null) {
            // It may have been done elsewhere, and then its next time is another one. That's only
            // sure with the latest, which doesn't load during maintenance or when signed out.
            if (space.connection.value.loads > loads) return@run
            val title = intent.getStringExtra("title") ?: return@run
            return@run app.notifier.show(accountId, Push(title, "Not done yet, as your server can’t be reached. Try again later.", taskId, due, tag = taskId))
        }
        Actions(space).complete(listOf(task))
        space.settle()
        SyncWorker.send(context)
    }
}
