// Tasks that wait for a day, or for another task to be done.
// See `web/src/lib/waiting.ts`.

package com.timvisee.wobbo.core

/** Such as “until Friday” and “until “Buy paint” is done”. Leaves out what is over. */
fun formatWait(waitUntil: String?, waitsFor: String?, today: String, /** Whether it can't be seen. */ isElsewhere: Boolean = false, name: (String) -> String?): String {
    val other = if (isElsewhere) "a task in another project" else waitsFor?.let(name)?.let { "“${plainOf(it)}”" }
    return listOfNotNull(
        waitUntil?.takeIf { it > today }?.let { "until ${inText(it, today)}" },
        other?.let { "until $it is done" },
    ).joinToString(" and ")
}

/** Until when the next occurrence of a repeating task waits: as long before its date as this one did. */
fun movedAlong(waitUntil: String?, due: String, next: String): String? =
    if (waitUntil != null && waitUntil <= due) addDays(next, -daysBetween(waitUntil, due)) else null

/** The tasks that a task can wait for, so without going in circles. */
fun waitCandidates(tasks: List<Task>, task: Task): List<Task> = waitable(tasks, task).let { can -> tasks.filter(can) }

/** Tells for each task whether this one can wait for it. */
fun waitable(tasks: List<Task>, task: Task): (Task) -> Boolean {
    val byId = tasks.associateBy { it.id }
    val parents = generateSequence(task) { byId[it.parentId] }.take(MAX_LEVELS * 2).map { it.id }.toSet()
    val next = HashMap<String, MutableList<String>>()
    for (each in tasks) for (on in listOfNotNull(each.parentId, each.waitsFor)) next.getOrPut(on) { mutableListOf() }.add(each.id)
    // Everything that waits for the task, also as a part of what waits.
    val later = hashSetOf(task.id)
    val queue = ArrayDeque(later)
    while (queue.isNotEmpty()) for (other in next[queue.removeFirst()].orEmpty()) if (later.add(other)) queue.add(other)
    return { !it.isDone && it.id !in later && it.id !in parents }
}
