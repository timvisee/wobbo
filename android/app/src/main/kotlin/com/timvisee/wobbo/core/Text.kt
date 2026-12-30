// Finding and showing text, see `fold.ts`, `prose.ts` and `people.ts` in `web/src/lib`.

package com.timvisee.wobbo.core

import java.text.Normalizer

private val MARKS = Regex("""\p{M}""")
private val NOT_WORDS = Regex("""[^\p{L}\p{N}]+""")

/** Text to compare with, so that “cafe” finds “Café”. */
fun fold(text: String): String = Normalizer.normalize(text, Normalizer.Form.NFD).replace(MARKS, "").lowercase()

/** Whether every word is the start of one in the text. Both have to be folded. */
fun startsWords(text: String, words: List<String>): Boolean {
    val plain = " $text ${text.replace(NOT_WORDS, " ")}"
    return words.all { " $it" in plain }
}

fun wordsOf(query: String): List<String> = fold(query).split(Regex("""\s+""")).filter { it.isNotEmpty() }

/** From how many people on it helps to search. */
const val MANY = 8

fun findPeople(people: List<Member>, query: String): List<Member> {
    val words = wordsOf(query)
    return people.filter { person -> fold("${person.name} ${person.email}").let { text -> words.all { it in text } } }
}

sealed interface Block {
    data class Text(val text: String) : Block

    /** [line] is where it is in the text. [done] is only there for checkboxes. */
    data class Item(val text: String, val marker: String, val depth: Int, val line: Int, val done: Boolean?) : Block
}

private val ITEM = Regex("""^(\s*)([-*•]|\d{1,3}[.)])\s+(?:\[([ xX])]\s+)?(.*\S.*)$""")

/** Cuts text up in list items and everything between them. */
fun blocksOf(text: String): List<Block> {
    val blocks = mutableListOf<Block>()
    text.split('\n').forEachIndexed { line, content ->
        val item = ITEM.matchEntire(content)
        val last = blocks.lastOrNull()
        if (item != null) {
            val (indent, marker, _, words) = item.destructured
            val depth = minOf(4, indent.replace("\t", "  ").length / 2)
            blocks += Block.Item(words, if (marker[0].isDigit()) marker else "•", depth, line, item.groups[3]?.value?.let { it != " " })
        } else if (last is Block.Text) blocks[blocks.lastIndex] = Block.Text("${last.text}\n$content")
        else blocks += Block.Text(content)
    }
    return blocks
}

private val BOX = Regex("""\[([ xX])]""")

/** Checks or unchecks the box on a line. */
fun toggleBox(text: String, line: Int): String = text.split('\n').mapIndexed { i, content ->
    if (i == line) BOX.replaceFirst(content, if (BOX.find(content)?.groupValues?.get(1) == " ") "[x]" else "[ ]") else content
}.joinToString("\n")

private val URLS = Regex("""https?://[^\s<>"]*[^\s<>".,;:!?)\]']""")

fun linksIn(text: String): List<IntRange> = URLS.findAll(text).map { it.range }.toList()

/** Long addresses are mostly noise. The start tells where it goes. */
fun shortUrl(url: String): String = if (url.length > 60) "${url.replace(Regex("""^https?://(www\.)?"""), "").take(45)}…" else url

private val LIST_LINE = Regex("""^(\s*)([-*•]|\d{1,3}[.)])(\s+)(\[[ xX]]\s+)?(.*)$""")

/**
 * What Enter does within a list: start the next item, or end the list on an empty one.
 * Returns how much to remove before the cursor and what to insert, or null when it isn't in a list.
 */
fun continueList(before: String): Pair<Int, String>? {
    val line = before.substringAfterLast('\n')
    val (indent, marker, gap, box, item) = LIST_LINE.matchEntire(line)?.destructured ?: return null
    if (item.isBlank()) return line.length to ""
    val next = if (marker[0].isDigit()) "${marker.dropLast(1).toInt() + 1}${marker.last()}" else marker
    return 0 to "\n$indent$next$gap${if (box.isNotEmpty()) "[ ] " else ""}"
}

/** The name of a label as the server stores it. */
fun cleanLabel(name: String): String = name.trim().trimStart('@').trim().replace(Regex("""\s+"""), "-")

fun plural(n: Int, word: String): String = "$n $word${if (n == 1) "" else "s"}"

/** For in questions. */
fun quoted(name: String): String = "“${if (name.length > 80) "${name.take(79)}…" else name}”"
