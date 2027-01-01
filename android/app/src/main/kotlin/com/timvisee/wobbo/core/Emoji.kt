// Finds emoji by their name. See `web/src/lib/emoji.ts`.

package com.timvisee.wobbo.core

class Emoji(val emoji: String, val name: String, /** Everything to find it by. */ val words: List<String>)
class EmojiGroup(val name: String, val emoji: List<Emoji>)

private val BETWEEN = Regex("""[^\p{L}\p{N}]+""")

/** Leaves out those that can't be shown here. */
fun readEmoji(data: String, canShow: (String) -> Boolean): List<EmojiGroup> {
    val groups = mutableListOf<Pair<String, MutableList<Emoji>>>()
    for (line in data.lines()) {
        if (line.startsWith("# ")) groups += line.drop(2) to mutableListOf()
        else if (' ' in line) {
            val emoji = line.substringBefore(' ').removePrefix("+")
            if (!canShow(emoji)) continue
            val about = line.substringAfter(' ')
            groups.last().second += Emoji(emoji, about.substringBefore('|'), fold(about).split(BETWEEN))
        }
    }
    return groups.map { (name, emoji) -> EmojiGroup(name, emoji) }
}

/** Those with every word, by name first. Also finds one that is typed or pasted. */
fun searchEmoji(groups: List<EmojiGroup>, text: String): List<Emoji> {
    val all = groups.flatMap { it.emoji }
    lastEmoji(text)?.let { typed -> return listOf(all.find { it.emoji == typed } ?: Emoji(typed, "This one", emptyList())) }
    val wanted = fold(text).split(BETWEEN).filter { it.isNotEmpty() }
    return all.filter { each -> wanted.all { part -> each.words.any { it.startsWith(part) } } }.sortedBy { each ->
        val name = fold(each.name)
        val parts = name.split(BETWEEN)
        if (name == wanted.joinToString(" ")) 0 else if (wanted.all { it in parts }) 1 else if (wanted.all { it in name }) 2 else 3
    }
}

/** The last one in a text, however long it is. */
fun lastEmoji(text: String): String? {
    val clean = text.trim()
    if (clean.isEmpty()) return null
    val iterator = java.text.BreakIterator.getCharacterInstance().apply { setText(clean) }
    val last = clean.substring(iterator.preceding(iterator.last()).coerceAtLeast(0))
    return last.takeIf { it.codePoints().anyMatch { code -> code in 0x2190..0x2BFF || code in 0x1F000..0x1FAFF } }
}
