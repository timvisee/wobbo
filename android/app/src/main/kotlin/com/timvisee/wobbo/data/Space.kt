// Everything of one account, kept in sync with its server. See `web/src/lib/sync.svelte.ts`.
//
// Changes are applied to the local state right away and put in a queue, which is
// stored on the device. The queue is sent to the server in order, whenever it can
// be reached. Once it is empty, the state is loaded from the server again to pick
// up changes by others. The server handles changes that are sent twice.

package com.timvisee.wobbo.data

import com.timvisee.wobbo.core.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.InternalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.job
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import java.io.IOException
import java.util.concurrent.atomic.AtomicInteger

private const val RETRY_MS = 5_000L
private const val MAX_RETRY_MS = 60_000L
private const val CLOSED_RETRY_MS = 15_000L

data class Connection(
    val online: Boolean = true,
    /** Number of changes that were not sent yet. */
    val waiting: Int = 0,
    /** Whether the latest state was loaded since opening the app. */
    val loaded: Boolean = false,
    /** Increases when something may have changed elsewhere, for what isn't part of the state. */
    val loads: Int = 0,
    /** Something between us and the server wants people to sign in first. */
    val blocked: Boolean = false,
    /** The server can be reached, but fails to save this change. */
    val stuck: Stuck? = null,
    /** What people should know while the server is closed for maintenance. */
    val closed: String? = null,
)

data class Stuck(val change: Change, val attempts: Int)

/** Something to tell for a moment. */
class Message(val text: String, val undo: (() -> Unit)? = null, val error: Boolean = false, val done: Boolean = false)

/** A change for the server, and how to make the same one here. */
class Step(val method: String, val path: String, val body: JsonElement? = null, val name: String? = null, val apply: (Data) -> Data)

class Space(
    account: Account,
    private val database: Database,
    private val files: Files,
    /** The session ended. Changes that were not sent stay until the next one. */
    private val onSignedOut: suspend (Space) -> Unit,
    /** Something changed here, for reminders and such. */
    private val onChanged: (Space) -> Unit = {},
) {
    var account: Account = account
        private set
    val id get() = account.id
    val api = Api(account.server) { this.account.session }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /** Keeps what is stored in order. */
    private val writer = Dispatchers.IO.limitedParallelism(1)

    private val states: MutableStateFlow<State>
    val state: StateFlow<State>
    private val connections = MutableStateFlow(Connection())
    val connection: StateFlow<Connection> = connections
    private val problemList = MutableStateFlow(database.problems(id))
    val problems: StateFlow<List<Problem>> = problemList
    val messages = MutableSharedFlow<Message>(extraBufferCapacity = 8)

    /** Completed tasks that were deleted. Those are not part of the state, so lists leave these out. */
    val gone = MutableStateFlow<Set<String>>(emptySet())

    private val lock = Any()

    /** Changes that are being stored. */
    private var saving = 0

    /** Increases with every local change, to recognize outdated responses. */
    private var revision = 0

    /** What the server called the state that is shown, unless it changed here since. */
    private var tag: String? = null
    private var dragging = false

    init {
        val stored = files.loadState()
        val changes = database.changes(id)
        var data = stored?.data ?: Data()
        // The app may have closed before it could store what these changed.
        if (stored != null) data = replay(data, changes.filter { it.at >= stored.savedAt })
        states = MutableStateFlow(State(data, localDate()))
        state = states
        tag = if (changes.isEmpty()) stored?.tag else null
        connections.update { it.copy(waiting = changes.size) }
    }

    val isEmpty get() = state.value.user == null

    /** Continue with a new session, starting from what the server has. */
    fun signedIn(account: Account, data: Data) {
        this.account = account
        synchronized(lock) {
            revision++
            tag = null
            states.update { State(replay(data, database.changes(id)), localDate(), it.drafts) }
        }
        connections.update { it.copy(stuck = null, closed = null, online = true) }
        saveSoon()
        synchronizeSoon()
    }

    fun close() = scope.cancel()

    fun tell(text: String, undo: (() -> Unit)? = null, error: Boolean = false, done: Boolean = false) {
        messages.tryEmit(Message(text, undo, error, done))
    }

    fun setDrafts(drafts: Set<String>) = states.update { State(it.data, it.today, drafts) }

    /** Another day can start while the app is open. */
    fun updateToday() {
        val today = localDate()
        if (state.value.today != today) states.update { State(it.data, today, it.drafts) }
    }

    fun change(method: String, path: String, body: JsonElement? = null, name: String? = null, apply: (Data) -> Data) = change(listOf(Step(method, path, body, name, apply)))

    /** Make changes, now and on the server once possible. */
    fun change(steps: List<Step>) {
        if (steps.isEmpty()) return
        val at = System.currentTimeMillis()
        synchronized(lock) {
            revision++
            tag = null
            saving += steps.size
            states.update { State(steps.fold(it.data) { data, step -> step.apply(data) }, it.today, it.drafts) }
            connections.update { it.copy(waiting = it.waiting + steps.size) }
            scope.launch(writer) {
                try {
                    database.add(id, steps.map { Change(0, it.method, it.path, it.body, it.name, at) })
                } finally {
                    synchronized(lock) { saving -= steps.size }
                }
                launch(Dispatchers.Default) { synchronize() }
            }
        }
        saveSoon()
        onChanged(this)
    }

    // Storing the state takes a while when there is a lot, so it is done once for
    // changes that follow each other quickly. The changes themselves don't wait.

    private var saveJob: Job? = null
    private fun saveSoon() {
        synchronized(lock) {
            if (saveJob?.isActive == true) return
            saveJob = scope.launch {
                delay(400)
                synchronized(lock) { saveJob = null }
                save()
            }
        }
    }

    suspend fun save() = withContext(writer) {
        // From before the data, so that a change in between is made again.
        val at = System.currentTimeMillis()
        val (data, tag) = synchronized(lock) { state.value.data to tag }
        if (data.user == null || account.session == null) return@withContext
        // Without space it still works while it is open.
        runCatching { files.saveState(Stored(data, tag, at)) }
    }

    /** Wait until changes are stored. */
    suspend fun settle() {
        withContext(writer) {}
        save()
    }

    // Asking the server directly.

    /**
     * Do something that needs a connection. Returns nothing after showing a message
     * when it fails, or with [refused] when the server says no.
     */
    suspend fun request(method: String, path: String, body: JsonElement? = null, refused: (String) -> Unit = { tell(it, error = true) }): JsonElement? {
        // It may build on earlier changes.
        synchronize()
        val before = connection.value
        try {
            if (before.closed != null && before.waiting > 0) throw ApiError(before.closed, CLOSED)
            if (before.stuck != null) throw ApiError("Earlier changes have to be saved first, but the server can’t do that right now. Try again later", 500)
            if (before.waiting > 0) throw ApiError("", 0)
            val text = api.send(method, path, body, account.userId).text
            synchronize()
            return if (text.isEmpty()) JsonObject(emptyMap()) else Api.decode(text, JsonElement.serializer())
        } catch (error: ApiError) {
            if (error.isUnreachable) {
                disconnected(error)
                // It may have arrived, with only the answer getting lost.
                tell(if (before.online && before.waiting == 0) "The connection was lost. Check whether this worked, as it may have." else "This isn’t possible while offline", error = true)
            } else refused(error.message)
        }
        return null
    }

    /** Load something that isn't part of the state, or what it was last time. */
    suspend fun <T> load(path: String, type: KSerializer<T>, keep: Boolean = true): T? {
        try {
            val answer = api.send("GET", path, user = account.userId)
            val result = Api.decode(answer.text, type)
            if (keep && account.session != null) withContext(writer) { runCatching { files.save(path, answer.body) } }
            return result
        } catch (error: ApiError) {
            when {
                error.status == CLOSED -> closed(error)
                error.isUnreachable -> disconnected(error)
                error.status == 401 -> synchronizeSoon()
                else -> tell(error.message, error = true)
            }
        }
        return remembered(path, type)
    }

    /** What something was the last time that it was loaded. */
    suspend fun <T> remembered(path: String, type: KSerializer<T>): T? = withContext(Dispatchers.IO) {
        files.load(path)?.let { runCatching { json.decodeFromString(type, it.decodeToString()) }.getOrNull() }
    }

    /** The picture at the top of a project. */
    suspend fun picture(projectId: String, image: String): ByteArray? = withContext(Dispatchers.IO) {
        val name = "image:$image"
        files.load(name) ?: try {
            api.send("GET", "/projects/$projectId/images/$image").body.also { runCatching { files.save(name, it) } }
        } catch (error: ApiError) {
            null
        }
    }

    suspend fun keepPicture(image: String, bytes: ByteArray) = withContext(writer) { runCatching { files.save("image:$image", bytes) } }

    // Synchronizing.

    private val mutex = Mutex()
    private val wanted = AtomicInteger()
    private var finished = 0

    /** Send changes and load the latest state. */
    suspend fun synchronize() {
        val mine = wanted.incrementAndGet()
        mutex.withLock {
            // Someone else did it since.
            if (finished >= mine || account.session == null) return
            val upTo = wanted.get()
            try {
                sendChanges()
                loadState()
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                // Such as when the device is out of space.
                tell(error.message ?: "Something went wrong", error = true)
                retry()
            }
            finished = upTo
        }
    }

    private var soon: Job? = null
    fun synchronizeSoon() {
        synchronized(lock) {
            soon?.cancel()
            soon = scope.launch {
                delay(100)
                // Not cancelled by the next one once it runs.
                scope.launch { synchronize() }
            }
        }
    }

    private suspend fun sendChanges() {
        var changes = withContext(writer) { database.changes(id) }
        if (changes.none { it.id == connection.value.stuck?.change?.id }) connections.update { it.copy(stuck = null) }
        while (changes.isNotEmpty()) {
            if (!send(changes[0])) break
            changes = changes.drop(1)
            // Shows that it gets somewhere when there are many.
            countWaiting()
        }
        countWaiting()
    }

    /** Not from the list that is being sent, as others may have been added since. */
    private suspend fun countWaiting() = withContext(writer) {
        val stored = database.countChanges(id)
        synchronized(lock) { connections.update { it.copy(waiting = stored + saving) } }
    }

    /** Send a change. Returns whether it is dealt with. */
    private suspend fun send(change: Change): Boolean {
        try {
            api.send(change.method, change.path, change.body, account.userId, change.at)
            withContext(writer) { database.remove(change) }
        } catch (error: ApiError) {
            if (isTemporary(error, change)) return false
            // Deleting or completing what is gone already is fine.
            if (error.status == 404 && (change.method == "DELETE" || change.path.endsWith("/complete"))) withContext(writer) { database.remove(change) }
            else when (rescue(change, error)) {
                null -> return false
                false -> refuse(change, if (error.status == 404) "it no longer exists" else error.message)
                true -> Unit
            }
        }
        connections.update { it.copy(stuck = null) }
        connected()
        return true
    }

    /** Whether to try again later. Never give up on a change when the server is to blame. */
    private suspend fun isTemporary(error: ApiError, change: Change): Boolean {
        // Something between us and the server can refuse or lose a single request, such
        // as a proxy with a limit. That shouldn't hold up everything after it forever.
        if (error.isUnreachable && !api.isReachable()) {
            disconnected(error)
            return true
        }
        if (error.status == 401) {
            signedOut()
            return true
        }
        if (error.status == CLOSED) {
            closed(error)
            return true
        }
        if (error.status in 1..499 && error.status != 408 && error.status != 429) return false
        val attempts = connection.value.stuck?.takeIf { it.change.id == change.id }?.attempts ?: 0
        connections.update { it.copy(stuck = Stuck(change, attempts + 1), online = true, blocked = false) }
        retry((RETRY_MS shl attempts.coerceAtMost(5)).coerceAtMost(MAX_RETRY_MS))
        return true
    }

    /** Say that a change is not going to be saved, along with what was written. */
    private suspend fun refuse(change: Change, reason: String) {
        val body = change.body as? JsonObject
        val written = listOfNotNull(body?.get("content").text, body?.get("description").text).filter { it.isNotEmpty() }.joinToString("\n\n")
        giveUp(change, "Couldn’t save ${change.name?.let(::quoted) ?: "a change"}: $reason", written.ifEmpty { null })
    }

    private suspend fun giveUp(change: Change, text: String, content: String? = null) = withContext(writer) {
        database.giveUp(id, change, text, content)
        problemList.value = database.problems(id)
    }

    fun dismiss(problem: Problem) {
        problemList.update { list -> list.filter { it.id != problem.id } }
        scope.launch(writer) { database.dismiss(problem) }
    }

    /** Give up on the change that the server fails to save, to get on with the rest. */
    suspend fun skipStuck() {
        mutex.withLock {
            val stuck = connection.value.stuck ?: return
            refuse(stuck.change, "the server failed, so it was skipped")
            connections.update { it.copy(stuck = null) }
        }
        synchronize()
    }

    /** Keep a new task when the place or person it was meant for is gone. Returns nothing to try again later. */
    private suspend fun rescue(change: Change, error: ApiError): Boolean? {
        val body = change.body as? JsonObject
        if (change.method != "POST" || change.path != "/tasks" || body == null) return false
        fun has(name: String) = body[name].let { it != null && it != JsonNull }
        fun without(vararg names: String) = JsonObject(body - names.toSet())
        val moved = error.status == 404 || Regex("section|part of|subtask", RegexOption.IGNORE_CASE).containsMatchIn(error.message)
        val nested = has("section_id") || has("parent_id")
        val name = state.value.project(body["project_id"].text)?.name
        val place = "to ${name?.let(::quoted) ?: "its project"}, because its ${if (has("parent_id")) "parent task" else "section"} is gone"
        val attempts = buildList {
            if (moved && has("project_id") && nested) add(without("section_id", "parent_id") to place)
            if (has("assignee_id")) {
                add(without("assignee_id") to "without assigning it, because that person has no access to the project anymore")
                if (has("project_id") && nested) add(without("assignee_id", "section_id", "parent_id") to "$place, and without assigning it")
            }
            if (moved || has("assignee_id")) add(without("project_id", "section_id", "parent_id", "assignee_id") to "to your inbox, because its project is gone")
        }
        for ((input, how) in attempts) {
            try {
                api.send(change.method, change.path, input, account.userId, change.at)
            } catch (error: ApiError) {
                if (isTemporary(error, change)) return null
                continue
            }
            giveUp(change, "${quoted(body["content"].text.orEmpty())} was added $how")
            return true
        }
        return false
    }

    private suspend fun loadState() {
        val (started, known) = synchronized(lock) {
            // The server doesn't know about these changes yet.
            if (connection.value.waiting > 0 || dragging || account.session == null) return
            revision to tag
        }
        val answer = try {
            api.send("GET", "/state", user = account.userId, known = known)
        } catch (error: ApiError) {
            when {
                error.status == 401 -> signedOut()
                error.isUnreachable -> disconnected(error)
                error.status == CLOSED -> closed(error)
                else -> retry()
            }
            return
        }
        connected()
        if (!answer.unchanged) {
            val loaded = Api.decode(answer.text, Data.serializer())
            synchronized(lock) {
                if (started != revision || dragging) return
                tag = answer.tag
                states.update { State(loaded.copy(comments = it.data.comments), it.today, it.drafts) }
            }
            val user = loaded.user!!
            if (user.name != account.name || user.email != account.email) {
                account = account.copy(name = user.name, email = user.email)
                withContext(writer) { database.save(account) }
            }
            saveSoon()
            onChanged(this)
        }
        connections.update { it.copy(loads = it.loads + 1, loaded = true) }
        loadMissingComments()
    }

    fun setDragging(value: Boolean) {
        synchronized(lock) { dragging = value }
        if (!value) synchronizeSoon()
    }

    /** Load the comments of a task, unless there are local changes. */
    suspend fun loadComments(taskId: String) = replaceComments { all ->
        all + (taskId to api.get("/tasks/$taskId/comments", ListSerializer(Comment.serializer())))
    }

    /** Have all comments at hand, for when the connection goes away. */
    private suspend fun loadMissingComments() {
        val data = state.value.data
        val missing = data.tasks.filter { it.commentCount != data.comments[it.id].orEmpty().size }
        if (missing.isEmpty()) return
        if (missing.size < 5) return missing.forEach { loadComments(it.id) }
        replaceComments { api.get("/comments", MapSerializer(String.serializer(), ListSerializer(Comment.serializer()))) }
    }

    private suspend fun replaceComments(load: suspend (Map<String, List<Comment>>) -> Map<String, List<Comment>>) {
        val started = synchronized(lock) { if (connection.value.waiting > 0) return else revision }
        try {
            val comments = load(state.value.data.comments)
            synchronized(lock) {
                if (started != revision) return
                states.update { state -> State(state.data.copy(comments = comments.filterKeys { state.task(it) != null }), state.today, state.drafts) }
            }
            saveSoon()
        } catch (error: ApiError) {
            if (error.isUnreachable) disconnected(error)
        }
    }

    // Connection.

    private var retryJob: Job? = null
    private var retryAt = 0L

    /** Check again in a while. */
    private fun retry(after: Long = RETRY_MS) {
        synchronized(lock) {
            // Keep an earlier one, or something that fails often would postpone it forever.
            val at = System.currentTimeMillis() + after
            if (!listening || (retryJob?.isActive == true && retryAt <= at)) return
            retryJob?.cancel()
            retryAt = at
            retryJob = scope.launch {
                delay(after)
                scope.launch { synchronize() }
            }
        }
    }

    private fun disconnected(error: ApiError? = null) {
        connections.update { it.copy(online = false, blocked = error?.blocked == true) }
        retry()
    }

    /** Changes stay here until the server opens again. */
    private fun closed(error: ApiError) {
        connections.update { it.copy(online = true, blocked = false, closed = error.message) }
        retry(CLOSED_RETRY_MS)
    }

    private fun connected() = connections.update { it.copy(online = true, blocked = false, closed = null) }

    private suspend fun signedOut() {
        connections.update { it.copy(loaded = false, stuck = null) }
        account = account.copy(session = null)
        withContext(writer) {
            database.save(account)
            files.clear()
        }
        synchronized(lock) {
            revision++
            tag = null
            states.update { State(Data(), it.today) }
        }
        onSignedOut(this)
    }

    /** Whether this account is on screen. */
    @Volatile
    private var listening = false
    private var listener: Job? = null

    @OptIn(InternalCoroutinesApi::class)
    /** Hear about changes from now on, for as long as the app is open. */
    fun listen() {
        synchronized(lock) {
            if (listening) return
            listening = true
            updateToday()
            listener = scope.launch {
                scope.launch { synchronize() }
                var failures = 0
                while (true) {
                    var opened = false
                    if (account.session != null) {
                        val call = api.events()
                        // Reading from it can't be interrupted.
                        val closer = coroutineContext.job.invokeOnCompletion(onCancelling = true, invokeImmediately = true) { call.cancel() }
                        try {
                            withContext(Dispatchers.IO) {
                                call.execute().use { response ->
                                    if (!response.isSuccessful || response.header("x-wobbo") == null) return@use
                                    opened = true
                                    failures = 0
                                    // Messages may have been missed.
                                    synchronizeSoon()
                                    val source = response.body.source()
                                    var event = ""
                                    while (true) {
                                        val line = source.readUtf8Line() ?: break
                                        if (line.startsWith("event:")) event = line.drop(6).trim()
                                        else if (line.isEmpty()) event = ""
                                        else if (line.startsWith("data:") && event.isEmpty()) synchronizeSoon()
                                    }
                                }
                            }
                        } catch (error: IOException) {
                            // Losing the connection is a hint to check right away.
                        } finally {
                            closer.dispose()
                        }
                    }
                    ensureActive()
                    if (opened) synchronizeSoon()
                    delay((2_000L shl failures).coerceAtMost(MAX_RETRY_MS))
                    if (failures < 5) failures++
                }
            }
        }
    }

    fun rest() {
        synchronized(lock) {
            listening = false
            listener?.cancel()
            listener = null
            retryJob?.cancel()
        }
        scope.launch { save() }
    }

    /** The device found another network. */
    fun reconnect() {
        if (!connection.value.online || connection.value.waiting > 0) synchronizeSoon()
    }

    /** End the session, also on the server if it can be reached. */
    suspend fun signOut() {
        runCatching { api.send("POST", "/auth/logout", quick = true) }
        close()
        withContext(Dispatchers.IO) {
            database.delete(id)
            files.clear()
        }
    }
}

/**
 * Makes changes that wait again in a copy of the state from before them. Only for
 * the last moment before the app closed, so it knows what people do most.
 */
fun replay(start: Data, changes: List<Change>): Data = changes.fold(start) { data, change ->
    val parts = change.path.split('/')
    val body = change.body as? JsonObject ?: JsonObject(emptyMap())
    val task = data.task(parts.getOrNull(2))
    val action = parts.getOrNull(3)
    when {
        parts.getOrNull(1) != "tasks" -> data
        // Making a change that is included already doesn't matter.
        change.method == "POST" && parts.size == 2 -> if (data.task(body["id"].text) != null) data else data.adding(listOf(body), change.at)
        task == null -> data
        change.method == "PATCH" && action == null -> data.changing(task.id, body)
        change.method == "DELETE" && action == null -> data.removing(task.id)
        change.method == "POST" && action == "complete" && task.dueDate == body["due_date"].text -> data.completing(task.id, body["today"].text ?: localDate(change.at), change.at)
        else -> data
    }
}
