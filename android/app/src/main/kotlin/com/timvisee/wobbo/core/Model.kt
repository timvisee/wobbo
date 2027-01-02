// What the server sends, see `web/src/lib/types.ts`. Dates are `YYYY-MM-DD` and
// times are `HH:MM`, both in local time.
@file:OptIn(ExperimentalSerializationApi::class)

package com.timvisee.wobbo.core

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNamingStrategy
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.encodeToJsonElement

val json = Json {
    ignoreUnknownKeys = true
    // Newer servers can have options that are not known here.
    coerceInputValues = true
    encodeDefaults = true
    namingStrategy = JsonNamingStrategy.SnakeCase
}

/** Nested tasks, including the one at the top. */
const val MAX_LEVELS = 6

@Serializable
data class User(
    val id: String,
    val email: String = "",
    val name: String = "",
    val isAdmin: Boolean = false,
    val hasPassword: Boolean = false,
    val hasSso: Boolean = false,
    val hasCalendar: Boolean = false,
    val twoStep: Boolean = false,
    val createdAt: Long = 0,
    /** When a demo account is deleted. Nothing for others. */
    val demoUntil: Long? = null,
    /** Only what was chosen, see [Settings]. */
    val settings: JsonObject = JsonObject(emptyMap()),
)

@Serializable
data class Member(val id: String, val name: String, val email: String = "", val disabled: Boolean = false)

@Serializable
data class Project(
    val id: String,
    val ownerId: String = "",
    val name: String,
    val color: String = "gray",
    val isInbox: Boolean = false,
    val archived: Boolean = false,
    val position: Double = 0.0,
    val favorite: Boolean = false,
    val layout: String = "list",
    val view: JsonObject? = null,
    val look: Look? = null,
    /** Whether everyone in it can change the name, color and look. */
    val membersEdit: Boolean = false,
    /** What only this user calls it. That is in `name` then, and what others see in `sharedName`. */
    val ownName: String? = null,
    val ownColor: String? = null,
    val sharedName: String? = null,
    val sharedColor: String? = null,
    /** Whether `look` is only for this user. What others see is in `sharedLook` then. */
    val ownLook: Boolean = false,
    val sharedLook: Look? = null,
    /** Set while it is only there to change a template. */
    val editing: Editing? = null,
) {
    val lookForAll get() = if (ownLook) sharedLook else look

    /** With a look of their own, or that of everyone. */
    fun withOwnLook(look: Look?) = copy(look = look, ownLook = true, sharedLook = lookForAll)
    fun withoutOwnLook() = copy(look = lookForAll, ownLook = false, sharedLook = null)
    fun withSharedLook(look: Look?) = copy(look = look, ownLook = false, sharedLook = null)

    val isBoard get() = layout == "board"
    val nameForAll get() = sharedName ?: name
    val colorForAll get() = sharedColor ?: color

    /** What someone calls it goes before what it's called for everyone. */
    fun changed(input: JsonObject): Project {
        val name = input["name"].text ?: nameForAll
        val color = input["color"].text ?: colorForAll
        val next = with(JsonObject(input - "name" - "color"))
        return next.copy(
            name = next.ownName ?: name, color = next.ownColor ?: color,
            sharedName = name.takeIf { next.ownName != null }, sharedColor = color.takeIf { next.ownColor != null },
        )
    }
}

@Serializable
data class Section(val id: String, val projectId: String, val name: String, val position: Double = 0.0, val archived: Boolean = false)

@Serializable
data class Schedule(val dueDate: String? = null, val dueTime: String? = null, val recurrence: String? = null)

@Serializable
data class Task(
    val id: String,
    val projectId: String,
    val sectionId: String? = null,
    val parentId: String? = null,
    val content: String,
    val description: String = "",
    /** From 1, most urgent, to 4. */
    val priority: Int = 4,
    val dueDate: String? = null,
    val dueTime: String? = null,
    val recurrence: String? = null,
    val assigneeId: String? = null,
    val createdBy: String? = null,
    val position: Double = 0.0,
    val completedAt: Long? = null,
    val createdAt: Long = 0,
    /** Left out of lists before this day. */
    val waitUntil: String? = null,
    /** Left out of lists until this task in the same project is done. */
    val waitsFor: String? = null,
    val labels: List<String> = emptyList(),
    val commentCount: Int = 0,
    /** Who take turns when it repeats, in order. */
    val turns: List<String> = emptyList(),
    val lastDoneAt: Long? = null,
    val guestName: String? = null,
) {
    val schedule get() = Schedule(dueDate, dueTime, recurrence)
    val isDone get() = completedAt != null
}

@Serializable
data class Comment(val id: String, val userId: String? = null, val userName: String? = null, val content: String, val createdAt: Long = 0)

@Serializable
data class Label(val name: String, val color: String = "gray", val favorite: Boolean = false)

@Serializable
data class Template(val id: String, val name: String, val data: TemplateData)

@Serializable
data class Problem(val name: String, val title: String = "", val detail: String = "", val since: Long = 0)

/** What administrators chose for everyone. */
@Serializable
data class Server(
    val name: String = "Wobbo",
    val version: String? = null,
    val announcement: String = "",
    val guestLinks: Boolean = true,
    val theme: String = "system",
    val accent: String = "green",
    val keepDeletedDays: Int = 30,
    val mail: Boolean = false,
    val maintenance: String? = null,
    /** Older servers can't sync. */
    val accountSync: Boolean = false,
    val problems: List<Problem> = emptyList(),
)

@Serializable
data class AuthInfo(
    val needsSetup: Boolean = false,
    val passwordLogin: Boolean = true,
    val sso: String? = null,
    val name: String = "Wobbo",
    val theme: String = "system",
    val accent: String = "green",
    val maintenance: String? = null,
    /** Whether apps can sign in. Older servers don't say. */
    val app: Boolean = false,
)

/** A project of the user that is the same as one of someone else. */
@Serializable
data class SameProject(val projectId: String, val otherId: String, /** What the other is called, and who it is of. */ val name: String, val owner: String)

/** What merging those does, by number of tasks. */
@Serializable
data class Merged(val moved: Int = 0, val same: Int = 0, val left: Int = 0, val comments: Int = 0)

/** What someone should know before they do it. See `doubles.ts` in `web/src/lib`. */
fun describeMerge(merged: Merged, owner: String): String {
    fun count(number: Int, what: String) = "$number $what${if (number == 1) "" else "s"}"
    val (moved, same, left, comments) = merged
    val parts = listOfNotNull(count(moved, "task").takeIf { moved > 0 }, count(comments, "comment").takeIf { comments > 0 })
    val one = moved + comments == 1
    return listOfNotNull(
        "${parts.joinToString(" and ")} that ${if (one) "is" else "are"} only in yours will move there, where everyone in it can see ${if (one) "it" else "them"}.".takeIf { parts.isNotEmpty() },
        "${count(same, "task")} ${if (same == 1) "is" else "are"} in both. Where these differ, the one of $owner stays.".takeIf { same > 0 },
        "${count(left, "task")} ${if (left == 1) "isn’t" else "aren’t"} in the other anymore and ${if (left == 1) "stays" else "stay"} in yours.".takeIf { left > 0 },
        "Your project then goes to the archive, so nothing is lost.",
    ).joinToString(" ")
}

/** Everything that the user can see, which is kept on the device. */
@Serializable
data class Mentioned(val id: String, val content: String)

@Serializable
data class Data(
    val user: User? = null,
    val projects: List<Project> = emptyList(),
    val sections: List<Section> = emptyList(),
    /** By project. */
    val members: Map<String, List<Member>> = emptyMap(),
    val tasks: List<Task> = emptyList(),
    /** Only those with settings, tasks can name others. */
    val labels: List<Label> = emptyList(),
    val templates: List<Template> = emptyList(),
    val server: Server = Server(),
    /** The task or project of each unread notification. */
    val unread: List<String> = emptyList(),
    /** Projects that are here twice. */
    val doubles: List<SameProject> = emptyList(),
    /** Completed tasks that open ones have a link to. */
    val mentioned: List<Mentioned> = emptyList(),
    /** Open tasks that others wait for, which this user can't see. */
    val waitsElsewhere: List<String> = emptyList(),
    /** By task. */
    val comments: Map<String, List<Comment>> = emptyMap(),
)

// Changes are sent as JSON with only the fields that change.

fun jsonOf(vararg fields: Pair<String, Any?>): JsonObject = JsonObject(fields.associate { (name, value) -> name to toJson(value) })

fun toJson(value: Any?): JsonElement = when (value) {
    null -> JsonNull
    is JsonElement -> value
    is String -> JsonPrimitive(value)
    is Number -> JsonPrimitive(value)
    is Boolean -> JsonPrimitive(value)
    is List<*> -> kotlinx.serialization.json.JsonArray(value.map(::toJson))
    is Schedule -> json.encodeToJsonElement(value)
    // The first version of the server doesn't take a position that is null.
    is Look -> JsonObject((json.encodeToJsonElement(value) as JsonObject).filterValues { it != JsonNull })
    is TemplateData -> json.encodeToJsonElement(value)
    else -> error("Can't send $value")
}

operator fun JsonObject.plus(other: JsonObject) = JsonObject(this.toMap() + other.toMap())

/** The same with other values for some fields. */
inline fun <reified T> T.with(input: JsonObject): T =
    json.decodeFromJsonElement(kotlinx.serialization.serializer(), JsonObject((json.encodeToJsonElement(this) as JsonObject).toMap() + input.toMap()))

val JsonElement?.text: String? get() = (this as? JsonPrimitive)?.takeIf { it.isString }?.content
