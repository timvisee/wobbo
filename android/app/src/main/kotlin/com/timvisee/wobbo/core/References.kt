// Links to other tasks, see `web/src/lib/references.ts`.

package com.timvisee.wobbo.core

/** For a name. */
private const val MAX = 2000
private val MARKS = Regex("""[\\`*_~]""")

fun taskUrl(server: String, id: String) = "${server.trimEnd('/')}/today?task=$id"

/** A name can have marks that mean something in Markdown. */
fun linkTo(server: String, task: Task) =
    "[${task.name.take(400).replace('[', '(').replace(']', ')').replace(MARKS) { "\\${it.value}" }}](${taskUrl(server, task.id)})"

private val LINK = Regex("""(?<=^|\s)\[([^\[\]\n]{1,1000})]\((https?://[^\s()<>]+)\)(?=[.,;:!?)]*(?:\s|$))""")

private val TASK_LINK = Regex("""(https?://[^\s()<>]*/today\?task=)([\w-]+)""")

/** Let links to tasks go to what those [became], by their old ID. */
fun relink(text: String, became: Map<String, String>): String =
    if (became.isEmpty()) text else TASK_LINK.replace(text) { link -> became[link.groupValues[2]]?.let { link.groupValues[1] + it } ?: link.value }

/** A name to edit, in which links to other tasks are `&` and what those are called. [idIn] knows the addresses of tasks. */
fun toTyped(content: String, idIn: (String) -> String?, find: (String) -> Task?): Pair<String, List<Task>> {
    val refs = mutableListOf<Task>()
    val text = LINK.replace(content) { link ->
        val id = idIn(link.groupValues[2]) ?: return@replace link.value
        // One that is gone keeps its name.
        val task = find(id) ?: Task(id = id, projectId = "", content = link.groupValues[1])
        val name = task.typedName
        if (name.isEmpty()) return@replace link.value
        refs += task
        "&$name"
    }
    return text to refs
}

/** What to type after `&`, on a single line. */
val Task.typedName: String get() = name.replace(SPACES, " ").trim()
private val SPACES = Regex("""\s+""")

/** A name can't be longer, so links are the first to go. */
fun fitting(content: String): String = if (content.length > MAX) plainOf(content) else content
