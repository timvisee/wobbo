package com.timvisee.wobbo.notify

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import com.timvisee.wobbo.app
import com.timvisee.wobbo.data.Actions
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** The system gives a receiver about ten seconds. */
private const val MAX_MS = 9_000L

private fun BroadcastReceiver.run(context: Context, block: suspend () -> Unit) {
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
    override fun onReceive(context: Context, intent: Intent) = run(context) { context.app.notifier.remind() }
}

/** What is chosen in a notification, without opening the app. */
class ActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = run(context) {
        val app = context.app
        val accountId = intent.getStringExtra("account") ?: return@run
        val taskId = intent.getStringExtra("task") ?: return@run
        intent.getStringExtra("tag")?.let(app.notifier::hide)
        if (intent.action == "later") return@run app.notifier.remindLater(accountId, taskId)
        val space = app.accounts.space(accountId) ?: return@run
        space.updateToday()
        val task = space.state.value.task(taskId)
        // It may have been done elsewhere, and then its next time is another one.
        if (task == null || task.isDone || "${task.dueDate}T${task.dueTime}" != intent.getStringExtra("due")) return@run
        Actions(space).complete(listOf(task))
        space.settle()
        SyncWorker.send(context)
    }
}
