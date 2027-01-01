// Tasks that wait for a day, or for another task in their project to be done.
// See `web/src/lib/waiting.ts`.

package com.timvisee.wobbo.core

/** Such as “until Friday” and “until “Buy paint” is done”. Leaves out what is over. */
fun formatWait(waitUntil: String?, waitsFor: String?, today: String, name: (String) -> String?): String {
    val other = waitsFor?.let(name)?.let(::plainOf)
    return listOfNotNull(
        waitUntil?.takeIf { it > today }?.let { "until ${inText(it, today)}" },
        other?.let { "until “$it” is done" },
    ).joinToString(" and ")
}

/** Until when the next occurrence of a repeating task waits: as long before its date as this one did. */
fun movedAlong(waitUntil: String?, due: String, next: String): String? =
    if (waitUntil != null && waitUntil <= due) addDays(next, -daysBetween(waitUntil, due)) else null

/** The tasks that a task can wait for, so without going in circles. */
fun waitCandidates(tasks: List<Task>, task: Task): List<Task> {
    val byId = tasks.associateBy { it.id }
    val parents = generateSequence(task) { byId[it.parentId] }.take(MAX_LEVELS * 2).map { it.id }.toSet()
    val next = HashMap<String, MutableList<String>>()
    for (each in tasks) for (on in listOfNotNull(each.parentId, each.waitsFor)) next.getOrPut(on) { mutableListOf() }.add(each.id)
    // Everything that waits for the task, also as a part of what waits.
    val later = hashSetOf(task.id)
    val queue = ArrayDeque(later)
    while (queue.isNotEmpty()) for (other in next[queue.removeFirst()].orEmpty()) if (later.add(other)) queue.add(other)
    return tasks.filter { it.projectId == task.projectId && !it.isDone && it.id !in later && it.id !in parents }
}
