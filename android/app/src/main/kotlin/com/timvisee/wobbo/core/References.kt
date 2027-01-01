// Links to other tasks, see `web/src/lib/references.ts`.

package com.timvisee.wobbo.core

private const val MAX = 20_000
private val MARKS = Regex("""[\\`*_~]""")

fun taskUrl(server: String, id: String) = "${server.trimEnd('/')}/today?task=$id"

/** A name can have marks that mean something in Markdown. */
fun linkTo(server: String, task: Task) =
    "[${task.content.take(400).replace('[', '(').replace(']', ')').replace(MARKS) { "\\${it.value}" }}](${taskUrl(server, task.id)})"

/** Add links to a description, other than those that are in there already. */
fun withLinks(description: String, server: String, tasks: List<Task>): String = tasks.fold(description) { text, task ->
    if ("task=${task.id}" in text) return@fold text
    listOf(text.trimEnd(), linkTo(server, task)).filter { it.isNotEmpty() }.joinToString("\n").takeIf { it.length <= MAX } ?: text
}
