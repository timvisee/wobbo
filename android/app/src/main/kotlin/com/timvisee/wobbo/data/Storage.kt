// What is kept on the device. Accounts and changes that were not sent yet are in a
// database. The rest can be loaded again, and is in files.

package com.timvisee.wobbo.data

import android.database.sqlite.SQLiteException
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import android.util.AtomicFile
import com.timvisee.wobbo.core.Data
import com.timvisee.wobbo.core.json
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap

/** Someone on a server. Without a [session] they have to sign in again. */
data class Account(val id: String, val server: String, val userId: String, val name: String, val email: String, val session: String?)

data class Change(val id: Long, val method: String, val path: String, val body: JsonElement?, /** What was changed, to mention when the server refuses it. */ val name: String?, val at: Long)

/** Something that could not be saved, with what was written. */
data class Problem(val id: Long, val text: String, val content: String?)

class Database(context: Context, private val vault: Vault) : SQLiteOpenHelper(context, "wobbo.db", null, 1) {
    init {
        setWriteAheadLoggingEnabled(true)
    }

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL("CREATE TABLE accounts (id TEXT PRIMARY KEY, server TEXT NOT NULL, user_id TEXT NOT NULL, name TEXT NOT NULL, email TEXT NOT NULL, session BLOB, UNIQUE (server, user_id))")
        // Numbers are never used again, as undoing refers to them.
        db.execSQL("CREATE TABLE changes (id INTEGER PRIMARY KEY AUTOINCREMENT, account TEXT NOT NULL REFERENCES accounts, method TEXT NOT NULL, path TEXT NOT NULL, body TEXT, name TEXT, at INTEGER NOT NULL)")
        db.execSQL("CREATE INDEX changes_account ON changes (account)")
        db.execSQL("CREATE TABLE problems (id INTEGER PRIMARY KEY AUTOINCREMENT, account TEXT NOT NULL REFERENCES accounts, text TEXT NOT NULL, content TEXT)")
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) = Unit

    private fun <T> read(sql: String, vararg args: String, row: (Cursor) -> T): List<T> =
        readableDatabase.rawQuery(sql, args).use { cursor -> buildList { while (cursor.moveToNext()) add(row(cursor)) } }

    fun accounts(): List<Account> = read("SELECT id, server, user_id, name, email, session FROM accounts ORDER BY rowid") {
        Account(it.getString(0), it.getString(1), it.getString(2), it.getString(3), it.getString(4), it.getBlob(5)?.let(vault::open))
    }

    fun save(account: Account) {
        val values = ContentValues().apply {
            put("server", account.server)
            put("user_id", account.userId)
            put("name", account.name)
            put("email", account.email)
            put("session", account.session?.let(vault::close))
        }
        if (writableDatabase.update("accounts", values, "id = ?", arrayOf(account.id)) == 0) {
            values.put("id", account.id)
            writableDatabase.insertOrThrow("accounts", null, values)
        }
    }

    fun delete(accountId: String) {
        try {
            transaction {
                for (table in listOf("changes", "problems")) delete(table, "account = ?", arrayOf(accountId))
                delete("accounts", "id = ?", arrayOf(accountId))
            }
        } catch (_: SQLiteException) {
            // A full device can't even do that. After starting again it's there, and asks to sign in.
        }
        synchronized(unstored) {
            unstored.remove(accountId)
            unstoredProblems.remove(accountId)
        }
    }

    fun changes(accountId: String): List<Change> = read("SELECT id, method, path, body, name, at FROM changes WHERE account = ? ORDER BY id", accountId) {
        Change(it.getLong(0), it.getString(1), it.getString(2), it.getString(3)?.let(json::parseToJsonElement), it.getString(4), it.getLong(5))
    }.filter { it.id !in finished } + unstoredOf(accountId)

    fun countChanges(accountId: String): Int = read("SELECT id FROM changes WHERE account = ?", accountId) { it.getLong(0) }.count { it !in finished } + unstoredOf(accountId).size

    /** Whether changes would be lost when the app is closed now. */
    fun isFull(accountId: String) = unstoredOf(accountId).isNotEmpty()

    /**
     * Changes of each account that didn't fit on the device. Those are sent like the others, but
     * are lost when the app is closed before that. Their IDs are below zero.
     *
     * Never lock this within a transaction, as adding does it the other way around.
     */
    private val unstored = HashMap<String, List<Change>>()
    private var lastUnstored = 0L
    /** The IDs of those that were stored after all, as they may be on their way to the server. */
    private val moved = HashMap<Long, Long>()
    /** Dealt with, but still there as a full device can't even remove them. Or they would be sent again and again. */
    private val finished = ConcurrentHashMap.newKeySet<Long>()
    private val unstoredProblems = HashMap<String, List<Problem>>()
    private fun idOf(change: Change) = synchronized(unstored) { moved[change.id] ?: change.id }
    private fun unstoredOf(accountId: String) = synchronized(unstored) { unstored[accountId].orEmpty() }

    /** Returns whether they are stored, and not only kept while the app is open. */
    fun add(accountId: String, changes: List<Change>): Boolean = synchronized(unstored) {
        // With the earlier ones, as the order matters. There may be room again.
        val all = unstored[accountId].orEmpty() + changes
        try {
            store(accountId, all)
            unstored.remove(accountId)
            true
        } catch (error: SQLiteException) {
            unstored[accountId] = all.map { if (it.id < 0) it else it.copy(id = --lastUnstored) }
            false
        }
    }

    private fun store(accountId: String, changes: List<Change>) {
        val ids = HashMap<Long, Long>()
        transaction {
            for (change in changes) {
                val id = insertOrThrow("changes", null, ContentValues().apply {
                    put("account", accountId)
                    put("method", change.method)
                    put("path", change.path)
                    put("body", change.body?.toString())
                    put("name", change.name)
                    put("at", change.at)
                })
                if (change.id < 0) ids[change.id] = id
            }
        }
        moved += ids
    }

    fun remove(change: Change) {
        val id = idOf(change)
        if (id >= 0) {
            finished += id
            try {
                for (each in finished.toList()) {
                    writableDatabase.delete("changes", "id = ?", arrayOf("$each"))
                    finished -= each
                }
            } catch (_: SQLiteException) {
                // Along with the next one.
            }
        } else synchronized(unstored) { for ((account, changes) in unstored.toMap()) unstored[account] = changes.filter { it.id != id } }
    }

    fun problems(accountId: String): List<Problem> = read("SELECT id, text, content FROM problems WHERE account = ? ORDER BY id", accountId) { Problem(it.getLong(0), it.getString(1), it.getString(2)) } +
        synchronized(unstored) { unstoredProblems[accountId].orEmpty() }

    /** Deals with a change that can't be saved, along with telling about it. Never only one of those. */
    fun giveUp(accountId: String, change: Change, text: String, content: String?) {
        val id = idOf(change)
        try {
            transaction {
                insertOrThrow("problems", null, ContentValues().apply {
                    put("account", accountId)
                    put("text", text)
                    put("content", content)
                })
                delete("changes", "id = ?", arrayOf("$id"))
            }
            if (id < 0) remove(change)
        } catch (_: SQLiteException) {
            synchronized(unstored) { unstoredProblems[accountId] = unstoredProblems[accountId].orEmpty() + Problem(--lastUnstored, text, content) }
            remove(change)
        }
    }

    fun dismiss(problem: Problem) {
        if (problem.id >= 0) writableDatabase.delete("problems", "id = ?", arrayOf("${problem.id}"))
        else synchronized(unstored) { for ((account, problems) in unstoredProblems.toMap()) unstoredProblems[account] = problems.filter { it.id != problem.id } }
    }

    private fun transaction(run: SQLiteDatabase.() -> Unit) = with(writableDatabase) {
        beginTransaction()
        try {
            run()
            setTransactionSuccessful()
        } finally {
            endTransaction()
        }
    }
}

/** The state from the server with local changes. The [tag] is there when it is exactly what the server has. */
@Serializable
data class Stored(val data: Data, val tag: String? = null, val savedAt: Long = 0)

/** The files of an account. */
class Files(context: Context, accountId: String) {
    private val folder = File(context.filesDir, "accounts/$accountId")
    private val state = AtomicFile(File(folder, "state.json"))

    fun loadState(): Stored? = runCatching { json.decodeFromString(Stored.serializer(), state.readFully().decodeToString()) }.getOrNull()
    fun saveState(stored: Stored) = write(state, json.encodeToString(Stored.serializer(), stored).encodeToByteArray())

    /** Something that isn't part of the state, by its path on the server. */
    fun load(name: String): ByteArray? = runCatching { AtomicFile(file(name)).readFully() }.getOrNull()
    fun save(name: String, bytes: ByteArray) = write(AtomicFile(file(name)), bytes)
    fun clear() = folder.deleteRecursively()

    private fun file(name: String) = File(folder, "loaded/" + MessageDigest.getInstance("SHA-256").digest(name.encodeToByteArray()).joinToString("") { "%02x".format(it) })

    private fun write(file: AtomicFile, bytes: ByteArray) {
        file.baseFile.parentFile?.mkdirs()
        val stream = file.startWrite()
        try {
            stream.write(bytes)
            file.finishWrite(stream)
        } catch (error: java.io.IOException) {
            file.failWrite(stream)
            throw error
        }
    }
}
