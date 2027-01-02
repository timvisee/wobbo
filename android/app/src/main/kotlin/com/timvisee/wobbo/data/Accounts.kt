package com.timvisee.wobbo.data

import com.timvisee.wobbo.notify.SyncWorker
import java.io.File
import kotlinx.coroutines.delay
import android.content.Context
import androidx.core.content.edit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** Everyone who signed in on this device, on any server. */
class Accounts(private val context: Context, vault: Vault, private val scope: CoroutineScope, private val onChanged: (Space) -> Unit, private val onRemoved: (String) -> Unit) {
    private val database = Database(context, vault)
    private val prefs = context.getSharedPreferences("app", Context.MODE_PRIVATE)
    private val spaces = HashMap<String, Space>()

    private val list = MutableStateFlow<List<Account>?>(null)
    /** Nothing until it is known. */
    val all: StateFlow<List<Account>?> = list
    private val opened = MutableStateFlow<Space?>(null)
    /** The one on screen. */
    val current: StateFlow<Space?> = opened
    private var visible = false

    /** Load the account that was open last. */
    suspend fun start() = withContext(Dispatchers.IO) {
        // The app and an alarm can both start it.
        starting.withLock {
            if (list.value != null) return@withLock
            val accounts = database.accounts()
            val last = prefs.getString("account", null)
            (accounts.find { it.id == last } ?: accounts.firstOrNull())?.let { show(space(it)) }
            list.value = accounts
            // What is left of those that were removed just before the app was closed.
            val known = accounts.map { "account ${it.id}" }
            for (name in File(context.applicationInfo.dataDir, "shared_prefs").list().orEmpty().map { it.removeSuffix(".xml") }) {
                if (name.startsWith("account ") && name !in known) context.deleteSharedPreferences(name)
            }
        }
    }
    private val starting = Mutex()

    private fun space(account: Account): Space = synchronized(spaces) { spaces.getOrPut(account.id) { Space(account, database, Files(context, account.id), ::signedOut, onChanged) } }

    suspend fun space(id: String): Space? {
        start()
        return withContext(Dispatchers.IO) { synchronized(spaces) { list.value?.find { it.id == id }?.let(::space) } }
    }

    private fun show(space: Space?) {
        val before = opened.value
        if (before === space) return
        before?.rest()
        // Nothing else looks after those of an account that isn't open.
        if (before != null) scope.launch {
            // A page that closes can still change something.
            delay(500)
            if (before.connection.value.waiting > 0) SyncWorker.send(context)
        }
        opened.value = space
        prefs.edit { putString("account", space?.id) }
        if (visible) space?.listen()
    }

    suspend fun open(id: String) = space(id)?.let(::show)

    fun setVisible(value: Boolean) {
        visible = value
        opened.value?.let { if (value) it.listen() else it.rest() }
    }

    /** Add an account, or continue with one that was signed out. */
    suspend fun add(signedIn: SignedIn): Space = withContext(Dispatchers.IO) {
        start()
        val user = signedIn.data.user!!
        val own = list.value!!.filter { it.userId == user.id }
        val known = own.find { it.server == signedIn.server } ?: own.find { isUpgrade(it.server, signedIn.server) }
        // The one that this replaces shouldn't stay around in the list of devices.
        val previous = known?.let { synchronized(spaces) { spaces[it.id] }?.account?.session ?: it.session }
        val account = Account(known?.id ?: newId(), signedIn.server, user.id, user.name, user.email, signedIn.session)
        database.save(account)
        var open = synchronized(spaces) { spaces[account.id] }
        var replaced = false
        if (open != null && open.account.server != account.server) {
            // It keeps using the address that it was made with.
            open.settle()
            open.replaced()
            open = null
            replaced = true
        }
        if (open != null) open.signedIn(account, signedIn.data) else Files(context, account.id).saveState(Stored(signedIn.data))
        // Together, or a notification could open the old one again in between.
        synchronized(spaces) {
            if (open == null) spaces.remove(account.id)
            list.value = list.value!!.filter { it.id != account.id } + account
        }
        if (replaced) scope.launch {
            delay(1500)
            // What the one before still stored.
            space(account).synchronizeSoon()
        }
        if (previous != null) scope.launch { runCatching { Api(account.server) { previous }.send("POST", "/auth/logout") } }
        space(account).also {
            show(it)
            onChanged(it)
        }
    }

    private suspend fun signedOut(space: Space) {
        // Not right here, as this is called from what that stops.
        if (space.isOver) return Unit.also { scope.launch { remove(space) } }
        list.value = list.value?.map { if (it.id == space.id) space.account else it }
        onRemoved(space.id)
    }

    /** Also forgets what was not sent yet. */
    suspend fun remove(space: Space) {
        space.signOut()
        synchronized(spaces) { spaces.remove(space.id) }
        onRemoved(space.id)
        val left = list.value.orEmpty().filter { it.id != space.id }
        if (opened.value === space) {
            opened.value = null
            show(left.firstOrNull()?.let { withContext(Dispatchers.IO) { space(it) } })
        }
        list.value = left
        // What was being typed, among other things. A page that closes still keeps that for a moment.
        scope.launch {
            delay(1500)
            context.deleteSharedPreferences("account ${space.id}")
        }
    }
}

/** Whether a server got HTTPS since. Never the other way around. */
private fun isUpgrade(before: String, now: String) = !before.isEncrypted && now.isEncrypted && before.substringAfter("://") == now.substringAfter("://")
