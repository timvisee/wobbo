// Notifications from the server while the app is closed, with UnifiedPush. An app
// that people choose, such as ntfy, keeps the connection for that. The server sends
// what it sends to browsers too, encrypted for this device, see `src/push.rs`.

package com.timvisee.wobbo.notify

import android.content.Context
import com.timvisee.wobbo.app
import com.timvisee.wobbo.core.json
import com.timvisee.wobbo.core.jsonOf
import com.timvisee.wobbo.data.ApiError
import com.timvisee.wobbo.data.Space
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.PushService
import org.unifiedpush.android.connector.UnifiedPush
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage

/** The ways to get notifications, see `src/notify.rs`. */
@Serializable
data class NotifyStatus(
    /** Whether the server sends anything. */
    val allowed: Boolean = false, val local: Boolean = false, val pushKey: String? = null, val pushProblem: String? = null,
    /** Missing when the server can't send email. */
    val email: Email? = null, val ntfy: Ntfy? = null,
) {
    @Serializable
    data class Email(val address: String, val on: Boolean = false, val problem: String? = null)
    @Serializable
    data class Ntfy(val url: String, val hasToken: Boolean = false, val problem: String? = null)
}

/** The instance is the ID of the account. */
class PushReceiver : PushService() {
    override fun onNewEndpoint(endpoint: PushEndpoint, instance: String) {
        val keys = endpoint.pubKeySet ?: return
        app.scope.launch {
            val space = app.accounts.space(instance) ?: return@launch
            val body = jsonOf("endpoint" to endpoint.url, "p256dh" to keys.pubKey, "auth" to keys.auth)
            val accepted = try {
                space.api.send("PUT", "/me/notifications/push", body, space.account.userId)
                true
            } catch (error: ApiError) {
                false
            }
            app.notifier.setPushed(instance, accepted)
        }
    }

    override fun onMessage(message: PushMessage, instance: String) {
        if (!message.decrypted) return
        val push = runCatching { json.decodeFromString(Push.serializer(), message.content.decodeToString()) }.getOrNull() ?: return
        if (app.notifier.isOn(instance)) app.notifier.receive(instance, push)
    }

    override fun onRegistrationFailed(reason: FailedReason, instance: String) = app.notifier.setPushed(instance, false)
    override fun onUnregistered(instance: String) = app.notifier.setPushed(instance, false)

    companion object {
        /** Apps that can keep the connection. */
        fun distributors(context: Context): List<String> = UnifiedPush.getDistributors(context)

        /** Ask for messages. Returns whether the server and the device can do that. */
        suspend fun start(context: Context, space: Space, distributor: String): Boolean {
            val status = try {
                space.api.get("/me/notifications", NotifyStatus.serializer())
            } catch (error: ApiError) {
                return false
            }
            if (!status.allowed || status.pushKey == null) return false
            UnifiedPush.saveDistributor(context, distributor)
            return runCatching { UnifiedPush.register(context, space.id, null, status.pushKey) }.isSuccess
        }

        /** Addresses can change, so repeat it now and then. */
        suspend fun renew(context: Context, space: Space) {
            if (context.app.notifier.isOn(space.id)) UnifiedPush.getAckDistributor(context)?.let { start(context, space, it) }
        }

        fun stop(context: Context, accountId: String) {
            context.app.notifier.setPushed(accountId, false)
            runCatching { UnifiedPush.unregister(context, accountId) }
        }
    }
}
