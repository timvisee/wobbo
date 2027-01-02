// Preferences that are part of the account, see `web/src/lib/settings.svelte.ts`.

package com.timvisee.wobbo.core

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull

@Serializable
data class Planned(val date: String = "", val ids: List<String> = emptyList())

@Serializable
data class Settings(
    val accent: String? = null,
    val home: String = "today",
    /** 0 for Monday up to 6 for Sunday. */
    val weekStart: Int = 0,
    val timeFormat: String = "auto",
    val goal: Int = 5,
    val timezone: String? = null,
    val planHint: Boolean = true,
    val looks: Boolean = true,
    /** Which subtasks are shown until someone folds or unfolds them. */
    val subtasks: String = "projects",
    val foldSections: Boolean = false,
    val completedIn: String = "section",
    val notifyDue: Boolean = true,
    /** How many minutes before a task is due. */
    val notifyBefore: Int = 0,
    val notifyOverview: Boolean = false,
    val notifyOverviewAt: String = "08:00",
    val notifyAssigned: Boolean = false,
    val notifyComments: Boolean = false,
    /** The day that planning was put off. */
    val planLater: String? = null,
    val planned: Planned? = null,
    val look: Appearance? = null,
    val views: Map<String, JsonObject> = emptyMap(),
)

fun settingsOf(user: User?): Settings = user?.let {
    // A single value that makes no sense shouldn't reset all others.
    runCatching { json.decodeFromJsonElement(Settings.serializer(), it.settings) }.getOrElse { _ ->
        it.settings.entries.fold(Settings()) { all, (name, value) ->
            runCatching { all.with<Settings>(JsonObject(mapOf(name to value))) }.getOrDefault(all)
        }
    }
} ?: Settings()

/** Features that people can do without. Turning one off hides the ways to start using it. */
enum class Feature(val icon: String, val title: String, val about: String) {
    Plan("sun", "Plan my day", "Go through your tasks and pick what to do today"),
    Templates("template", "Templates", "Save projects and tasks to use them again, such as a packing list"),
    Chores("repeat", "Chores", "Take turns with others, and repeat roughly every so often"),
    Waiting("wait", "Waiting tasks", "Hide a task until a day, or until another task is done"),
    Statistics("chart", "Statistics", "See how much you complete, with a daily goal");

    val key get() = "feature_${name.lowercase()}"
}

fun User?.uses(feature: Feature): Boolean = (this?.settings?.get(feature.key) as? JsonPrimitive)?.booleanOrNull ?: true

val ACCENTS = mapOf("green" to "Green", "apricot" to "Apricot", "blue" to "Blue", "violet" to "Violet", "rose" to "Rose", "amber" to "Amber", "slate" to "Slate")
val PRIORITY_NAMES = listOf("", "Urgent", "High", "Medium", "None")

/** For projects and labels. */
val COLORS = linkedMapOf(
    "gray" to 0xff8a9099, "red" to 0xffd5484a, "orange" to 0xffe07b2e, "yellow" to 0xffd3a11b, "green" to 0xff4f9d4a,
    "teal" to 0xff26968a, "blue" to 0xff3f83d6, "purple" to 0xff8a63cf, "pink" to 0xffcf5a9b, "brown" to 0xff96694c,
)

fun colorOf(name: String): Long = COLORS[name] ?: COLORS.getValue("gray")
