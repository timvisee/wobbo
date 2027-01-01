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
    data class Quote(val text: String) : Block
    data class Code(val text: String) : Block
    data class Heading(val text: String, val level: Int) : Block
    data object Rule : Block

    /** [line] is where it is in the text. [done] is only there for checkboxes. */
    data class Item(val text: String, val marker: String, val depth: Int, val line: Int, val done: Boolean?) : Block
}

private val ITEM = Regex("""^(\s*)([-*•]|\d{1,3}[.)])\s+(?:\[([ xX])]\s+)?(\S.*)$""")
private val HEADING = Regex("""^(#{1,6})\s+(\S.*)$""")
private val RULE = Regex("""^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$""")
private val QUOTE = Regex("""^ {0,3}> ?(.*)$""")
private val FENCE = Regex("""^ {0,3}```[^`]*$""")

/** Titles can end with marks too. Without a pattern, as that takes long with many spaces. */
private fun withoutEnd(title: String): String {
    val text = title.trimEnd()
    val bare = text.trimEnd('#')
    return if (bare.length < text.length && bare.lastOrNull()?.isWhitespace() == true) bare.trimEnd() else text
}

/** Cuts text up in list items, headings and such, and everything between them. */
fun blocksOf(text: String): List<Block> {
    val blocks = mutableListOf<Block>()
    // The code that this is in, until the line that ends it.
    var code: MutableList<String>? = null
    text.split('\n').forEachIndexed { line, content ->
        val inside = code
        if (FENCE.matches(content)) {
            if (inside != null) blocks += Block.Code(inside.joinToString("\n"))
            code = if (inside == null) mutableListOf() else null
            return@forEachIndexed
        }
        if (inside != null) {
            inside += content
            return@forEachIndexed
        }
        val heading = HEADING.matchEntire(content)
        val quote = QUOTE.matchEntire(content)
        val item = ITEM.matchEntire(content)
        val last = blocks.lastOrNull()
        if (RULE.matches(content)) blocks += Block.Rule
        else if (heading != null) blocks += Block.Heading(withoutEnd(heading.groupValues[2]), heading.groupValues[1].length)
        // Lines of the same kind belong together.
        else if (quote != null) {
            if (last is Block.Quote) blocks[blocks.lastIndex] = Block.Quote("${last.text}\n${quote.groupValues[1]}") else blocks += Block.Quote(quote.groupValues[1])
        } else if (item != null) {
            val (indent, marker, _, words) = item.destructured
            val depth = minOf(4, indent.replace("\t", "  ").length / 2)
            blocks += Block.Item(words, if (marker[0].isDigit()) marker else "•", depth, line, item.groups[3]?.value?.let { it != " " })
        } else if (last is Block.Text) blocks[blocks.lastIndex] = Block.Text("${last.text}\n$content")
        else blocks += Block.Text(content)
    }
    code?.let { blocks += Block.Code(it.joinToString("\n")) }
    return blocks
}

sealed interface Inline {
    data class Text(val text: String) : Inline
    data class Code(val text: String) : Inline
    data class Bold(val parts: List<Inline>) : Inline
    data class Italic(val parts: List<Inline>) : Inline
    data class Struck(val parts: List<Inline>) : Inline

    /** An address that was typed as such has no [parts]. */
    data class Link(val url: String, val parts: List<Inline>? = null) : Inline
}

// What comes first wins, and of those at the same place the one that is first in here.
// How long they can be is limited, as looking for an end that isn't there takes long.
private val INLINE = Regex(listOf(
    """\\([\\`*_~\[\]#>+.)-])""",
    """(?<!`)(`{1,3})(?!`)([^\n]{1,2000}?)(?<!`)\2(?!`)""",
    """!?\[([^\[\]\n]{1,1000})\]\((https?://(?!\))[^\s()<>]*(?:\([^\s()<>]*\)[^\s()<>]*){0,20})\)""",
    """(https?://[^\s<>"]*[^\s<>".,;:!?)\]'*~])""",
    // Just a row of stars, which would take long to find an end for from every one of them.
    """\*{4,}""",
    """\*\*(?!\s)([^\n]{0,1000}?[^\s])\*\*(?!\*)""",
    """(?<![\p{L}\p{N}_])__(?![\s_])([^\n]{0,1000}?[^\s_])__(?![\p{L}\p{N}_])""",
    """~~(?![\s~])([^\n]{0,1000}?[^\s~])~~(?!~)""",
    """(?<![\p{L}\p{N}*])\*(?![\s*])((?:[^*\n]|\*\*[^*\n]{1,1000}\*\*){0,1000}?[^\s])\*(?![\p{L}\p{N}*])""",
    """(?<![\p{L}\p{N}_])_(?![\s_])([^_\n]{0,1000}?[^\s_])_(?![\p{L}\p{N}_])""",
).joinToString("|"))

/** What is in a piece of text, such as bold words and links. */
fun inlineOf(text: String, links: Boolean = true): List<Inline> {
    val parts = mutableListOf<Inline>()
    fun add(more: String) {
        val last = parts.lastOrNull()
        if (last is Inline.Text) parts[parts.lastIndex] = Inline.Text(last.text + more) else if (more.isNotEmpty()) parts += Inline.Text(more)
    }
    var end = 0
    for (match in INLINE.findAll(text)) {
        add(text.substring(end, match.range.first))
        end = match.range.last + 1
        fun group(i: Int) = match.groups[i]?.value
        val label = group(4)
        val url = group(6)
        when {
            group(1) != null -> add(group(1)!!)
            group(3) != null -> parts += Inline.Code(group(3)!!)
            // There are no links within a link.
            (label != null || url != null) && !links -> add(match.value)
            label != null -> parts += Inline.Link(group(5)!!, inlineOf(label, false))
            url != null -> parts += Inline.Link(url)
            (7..11).all { group(it) == null } -> add(match.value)
            else -> {
                val inside = { i: Int -> inlineOf(group(i)!!, links) }
                parts += if (group(7) != null) Inline.Bold(inside(7)) else if (group(8) != null) Inline.Bold(inside(8)) else if (group(9) != null) Inline.Struck(inside(9)) else Inline.Italic(inside(if (group(10) != null) 10 else 11))
            }
        }
    }
    add(text.substring(end))
    return parts
}

/** Only the words, for where there is no room for more than that. */
fun plainOf(text: String): String =
    // Most names have none of it, and some pages go through thousands of them.
    if (text.any { it in "\\`*_~[" }) plainOf(inlineOf(text)) else text

/** What a task is called, where its name can't have links and such. */
val Task.name: String get() = plainOf(content)

/** Whether a name looks different from how it was typed. */
fun hasMarks(text: String): Boolean = linksIn(text).isNotEmpty() || plainOf(text) != text

private fun plainOf(parts: List<Inline>): String = parts.joinToString("") { part ->
    when (part) {
        is Inline.Text -> part.text
        is Inline.Code -> part.text
        is Inline.Bold -> plainOf(part.parts)
        is Inline.Italic -> plainOf(part.parts)
        is Inline.Struck -> plainOf(part.parts)
        is Inline.Link -> part.parts?.let { plainOf(it) } ?: part.url
    }
}

/** The first line of a description, for in a list. */
fun summaryOf(description: String): String {
    // Long ones can be pages, of which this only needs the start.
    for (block in blocksOf(description.take(2000))) {
        val text = when (block) {
            is Block.Rule -> continue
            is Block.Text -> block.text
            is Block.Quote -> block.text
            is Block.Heading -> block.text
            is Block.Item -> block.text
            is Block.Code -> block.text
        }.trim().substringBefore('\n')
        if (text.isNotEmpty()) return if (block is Block.Code) text else plainOf(text)
    }
    return ""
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
