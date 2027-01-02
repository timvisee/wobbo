// The pieces that all pages are made of.

package com.timvisee.wobbo.ui

import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.geometry.Offset
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicSecureTextField
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.KeyboardActionHandler
import androidx.compose.foundation.text.input.TextFieldBuffer
import androidx.compose.foundation.text.input.TextFieldDecorator
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.material3.ripple
import androidx.compose.runtime.*
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalViewConfiguration
import androidx.compose.ui.platform.ViewConfiguration
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.core.plainOf
import com.timvisee.wobbo.data.Link
import kotlinx.coroutines.delay

val type @Composable get() = MaterialTheme.typography
val shapes @Composable get() = MaterialTheme.shapes

@Composable
fun Small(text: String, modifier: Modifier = Modifier, color: Color = tones.muted, maxLines: Int = Int.MAX_VALUE, align: TextAlign? = null) =
    Text(text, modifier, color, style = type.bodySmall, maxLines = maxLines, overflow = TextOverflow.Ellipsis, textAlign = align)

@Composable
fun IconButton(symbol: Symbol, label: String, modifier: Modifier = Modifier, color: Color = tones.muted, size: Dp = 21.dp, enabled: Boolean = true, turned: Float = 0f, onClick: () -> Unit) {
    Box(
        modifier.size(44.dp).alpha(if (enabled) 1f else 0.35f)
            .clickable(remember { MutableInteractionSource() }, ripple(bounded = false, radius = 22.dp), enabled, role = Role.Button, onClick = onClick).semantics { contentDescription = label },
        Alignment.Center,
    ) { Icon(symbol, color, size, modifier = Modifier.rotate(turned)) }
}

enum class Weight { Primary, Plain, Danger, Quiet }

@Composable
fun Button(text: String, modifier: Modifier = Modifier, kind: Weight = Weight.Plain, icon: Symbol? = null, enabled: Boolean = true, busy: Boolean = false, onClick: () -> Unit) {
    val tones = tones
    val color = when (kind) {
        Weight.Primary -> tones.onAccent
        Weight.Danger -> tones.danger
        Weight.Quiet -> tones.muted
        Weight.Plain -> tones.text
    }
    val shape = shapes.medium
    Row(
        modifier.heightIn(min = 44.dp).alpha(if (enabled) 1f else 0.45f).clip(shape)
            .background(if (kind == Weight.Primary) tones.accent else if (kind == Weight.Quiet) Color.Transparent else tones.raised, shape)
            .then(if (kind == Weight.Plain || kind == Weight.Danger) Modifier.border(1.dp, tones.line, shape) else Modifier)
            .clickable(enabled = enabled && !busy, role = Role.Button, onClick = onClick).padding(horizontal = 16.dp, vertical = 10.dp),
        Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
    ) {
        if (busy) CircularProgressIndicator(Modifier.size(17.dp), color, 2.dp) else if (icon != null) Icon(icon, color, 18.dp)
        Text(text, color = color, style = type.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
fun TextLink(text: String, modifier: Modifier = Modifier, color: Color = tones.accent, style: TextStyle = type.labelMedium, /** What it's for, when several say the same. */ about: String? = null, onClick: () -> Unit) =
    Text(text, modifier.then(if (about != null) Modifier.semantics { contentDescription = about } else Modifier).clip(shapes.small).clickable(role = Role.Button, onClick = onClick).padding(horizontal = 6.dp, vertical = 8.dp), color, style = style)

@Composable
fun Heading(text: String, modifier: Modifier = Modifier, count: String = "", style: TextStyle = type.titleMedium, /** What it's in is the heading, as that can be folded. */ inside: Boolean = false) {
    val named = if (inside) modifier else modifier.semantics(true) { heading() }
    // Such as a date, which goes below it when they don't fit next to each other.
    if (count.length > 5) FlowRow(named, Arrangement.spacedBy(7.dp), itemVerticalAlignment = Alignment.CenterVertically) {
        Text(text, style = style, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Small(count, maxLines = 1)
    } else Row(named, verticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f, false), style = style, maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (count.isNotEmpty()) Small(count, Modifier.padding(start = 7.dp), maxLines = 1)
    }
}

@Composable
fun Line(modifier: Modifier = Modifier, color: Color = tones.lineSoft) = Box(modifier.fillMaxWidth().height(1.dp).background(color))

@Composable
fun Dot(color: Color, size: Dp = 10.dp, modifier: Modifier = Modifier) = Box(modifier.size(size).background(color, CircleShape))

/** What tells a project apart: its emoji or its color. */
@Composable
fun ProjectMark(project: Project?, modifier: Modifier = Modifier) = Box(modifier.width(20.dp * LocalDensity.current.fontScale.coerceAtLeast(1f)), Alignment.Center) {
    val emoji = project?.look?.emoji?.takeIf { state.settings.looks }
    if (project?.isInbox == true && emoji == null) Icon(Symbol.Inbox, tones.muted, 19.dp)
    else if (emoji != null) Text(emoji, fontSize = 15.sp, maxLines = 1) else Dot(colorNamed(project?.color))
}

private val personShades = COLORS.values.map { readable(Color(it).toHex(), "#ffffff", 4.5).toColor() }

@Composable
fun Avatar(id: String?, name: String, size: Dp = 24.dp, modifier: Modifier = Modifier) {
    val initials = remember(name) {
        val words = name.split(Regex("\\s+")).filter { it.isNotEmpty() }
        listOfNotNull(words.firstOrNull(), words.lastOrNull().takeIf { words.size > 1 }).joinToString("") { it.substring(0, it.offsetByCodePoints(0, 1)) }.uppercase()
    }
    Box(modifier.size(size).background(personShades[state.personColor(id ?: "0") % personShades.size], CircleShape).clearAndSetSemantics { contentDescription = name }, Alignment.Center) {
        // Has to fit, however large someone wants to read.
        val density = androidx.compose.ui.platform.LocalDensity.current
        Text(initials, color = Color.White, fontSize = with(density) { (size * 0.42f).toSp() }, lineHeight = with(density) { size.toSp() }, fontWeight = FontWeight.Bold, maxLines = 1)
    }
}

/** A small meter for how much it's time to do something again. */
@Composable
fun RipenessBar(ripeness: Ripeness, modifier: Modifier = Modifier) {
    val tones = tones
    val color = when (ripeness.phase) { Phase.Early -> tones.priority(4); Phase.Good -> tones.accent; Phase.Late -> tones.soon }
    Box(modifier.size(30.dp, 6.dp).clip(CircleShape).background(tones.line)) { Box(Modifier.fillMaxHeight().fillMaxWidth(ripeness.level.coerceIn(0.12f, 1f)).background(color, CircleShape)) }
}

/** An item in a menu. */
@Composable
fun Item(
    text: String, icon: Symbol? = null, modifier: Modifier = Modifier, danger: Boolean = false, chosen: Boolean = false, end: String? = null, about: String? = null, color: Color? = null, fill: Boolean = false,
    lead: (@Composable () -> Unit)? = null, /** For more to do with it. */ onLongClick: (() -> Unit)? = null, onClick: () -> Unit,
) {
    val tones = tones
    val ink = if (danger) tones.danger else tones.text
    Row(
        modifier.fillMaxWidth().heightIn(min = 50.dp).combinedClickable(role = Role.Button, onLongClickLabel = if (onLongClick != null) "More" else null, onLongClick = onLongClick, onClick = onClick).then(if (chosen) Modifier.semantics { selected = true } else Modifier).padding(horizontal = 20.dp, vertical = 8.dp),
        Arrangement.spacedBy(15.dp), Alignment.CenterVertically,
    ) {
        if (lead != null) lead() else if (icon != null) Icon(icon, color ?: if (danger) ink else tones.muted, 21.dp, fill)
        Column(Modifier.weight(1f)) {
            Text(text, color = ink, style = type.bodyLarge, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (about != null) Small(about)
        }
        if (end != null) Small(end, Modifier.widthIn(max = 150.dp), maxLines = 1)
        if (chosen) Icon(Symbol.Check, tones.accent, 19.dp)
    }
}

/** An on or off setting. */
@Composable
fun Toggle(title: String, about: String? = null, checked: Boolean, modifier: Modifier = Modifier, enabled: Boolean = true, onChange: (Boolean) -> Unit) = Row(
    modifier.fillMaxWidth().toggleable(checked, enabled, Role.Switch, onValueChange = onChange).padding(vertical = 9.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
) {
    Column(Modifier.weight(1f)) {
        Text(title, style = type.bodyLarge)
        if (about != null) Small(about)
    }
    val tones = tones
    Switch(
        checked, null, enabled = enabled,
        colors = SwitchDefaults.colors(checkedTrackColor = tones.accent, checkedThumbColor = tones.onAccent, uncheckedTrackColor = tones.hover, uncheckedBorderColor = tones.muted, uncheckedThumbColor = tones.muted),
    )
}

/** Pick one of a few, next to each other. */
@Composable
fun <T> Choices(options: List<Pair<T, String>>, value: T, modifier: Modifier = Modifier, onPick: (T) -> Unit) {
    val tones = tones
    Row(modifier.clip(shapes.medium).background(tones.hover).padding(3.dp).height(IntrinsicSize.Min)) {
        for ((option, title) in options) {
            val chosen = option == value
            val background by animateColorAsState(if (chosen) (if (tones.dark) tones.muted.copy(0.35f) else tones.raised) else Color.Transparent, label = "choice")
            Box(Modifier.weight(1f).heightIn(min = 38.dp).fillMaxHeight().clip(shapes.small).background(background).selectable(chosen, role = Role.RadioButton) { onPick(option) }.padding(horizontal = 6.dp), Alignment.Center) {
                Text(title, color = if (chosen) tones.text else tones.muted, style = type.labelMedium, fontWeight = if (chosen) FontWeight.SemiBold else null, maxLines = 2, textAlign = TextAlign.Center, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/** Pick one of many, in a sheet. */
@Composable
fun <T> Select(title: String, options: List<Pair<T, String>>, value: T, modifier: Modifier = Modifier, about: String? = null, onPick: (T) -> Unit) {
    val ui = ui
    Row(
        modifier.fillMaxWidth().clip(shapes.small).clickable(role = Role.DropdownList) {
            ui.sheet(title) { close -> for ((option, name) in options) Item(name, chosen = option == value) { close(); onPick(option) } }
        }.heightIn(min = 48.dp).padding(vertical = 8.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = type.bodyLarge)
            if (about != null) Small(about)
        }
        Text(options.find { it.first == value }?.second ?: "", Modifier.widthIn(max = 190.dp), tones.accent, style = type.labelMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Icon(Symbol.Down, tones.muted, 15.dp)
    }
}

/**
 * The text of a field, which changes before the screen does. Fast typing would
 * lose letters if each had to wait for the one before to be shown.
 */
class FieldText(value: String) {
    val state = TextFieldState(value)
    var onChange: (String) -> Unit = {}
    private var known = value

    /** Something else than typing changed it. */
    fun show(value: String) {
        if (value == known) return
        known = value
        if (value != state.text.toString()) state.setTextAndPlaceCursorAtEnd(value)
    }

    fun typed(text: String) {
        if (text == known) return
        known = text
        onChange(text)
    }
}

@Composable
fun rememberFieldText(value: String, onChange: (String) -> Unit): FieldText {
    val field = remember { FieldText(value) }
    SideEffect {
        field.onChange = onChange
        field.show(value)
    }
    // Undoing goes around the transformation of what is typed.
    LaunchedEffect(field) { snapshotFlow { field.state.text.toString() }.collect(field::typed) }
    return field
}

fun TextFieldBuffer.become(text: String, caret: Int = text.length) {
    replace(0, length, text)
    selection = TextRange(caret)
}

/** [clean] leaves out what doesn't belong in it. */
@Composable
fun Field(
    value: String, onChange: (String) -> Unit, modifier: Modifier = Modifier, label: String? = null, hint: String = "", type: KeyboardType = KeyboardType.Text, secret: Boolean = false, focus: Boolean = false,
    lines: Int = 1, max: Int = 2000, action: ImeAction = ImeAction.Done, icon: Symbol? = null, sentences: Boolean = type == KeyboardType.Text && !secret, clean: (String) -> String = { it }, onDone: (() -> Unit)? = null,
) = Column(modifier, Arrangement.spacedBy(5.dp)) {
    val tones = tones
    if (label != null) Text(label, style = MaterialTheme.typography.labelMedium, color = tones.muted)
    val requester = remember { FocusRequester() }
    if (focus) LaunchedEffect(Unit) {
        // Once the sheet is there.
        delay(150)
        runCatching { requester.requestFocus() }
    }
    val field = rememberFieldText(value, onChange)
    val cleaner by rememberUpdatedState(clean)
    // Always the same one, as another would interrupt the keyboard.
    val change = remember {
        InputTransformation {
            val typed = asCharSequence().toString()
            val cleaned = cleaner(typed).take(max)
            if (cleaned != typed) become(cleaned)
            field.typed(cleaned)
        }
    }
    val inside = Modifier.fillMaxWidth().focusRequester(requester).named(label ?: hint, field.state.text.isEmpty())
    val style = MaterialTheme.typography.bodyLarge.copy(color = tones.text)
    val options = KeyboardOptions(if (sentences) KeyboardCapitalization.Sentences else KeyboardCapitalization.None, sentences, if (secret) KeyboardType.Password else type, if (lines > 1) ImeAction.Default else action)
    val done = KeyboardActionHandler { default -> if (onDone != null) onDone() else default() }
    val frame = TextFieldDecorator { text ->
        Row(Modifier.heightIn(min = 46.dp).background(tones.raised, shapes.medium).border(BorderStroke(1.dp, tones.line), shapes.medium).padding(horizontal = 13.dp, vertical = 10.dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
            if (icon != null) Icon(icon, tones.muted, 18.dp)
            Box(Modifier.weight(1f)) {
                if (field.state.text.isEmpty()) Text(hint, color = tones.muted, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                text()
            }
            if (icon == Symbol.Search && field.state.text.isNotEmpty()) Box(Modifier.clickable(role = Role.Button) { onChange("") }.semantics { contentDescription = "Clear" }) { Icon(Symbol.Close, tones.muted, 17.dp) }
        }
    }
    if (secret) BasicSecureTextField(field.state, inside, inputTransformation = change, textStyle = style, keyboardOptions = options, onKeyboardAction = done, cursorBrush = SolidColor(tones.accent), decorator = frame)
    else BasicTextField(
        field.state, inside, inputTransformation = change, textStyle = style, keyboardOptions = options, onKeyboardAction = done, cursorBrush = SolidColor(tones.accent), decorator = frame,
        lineLimits = if (lines == 1) TextFieldLineLimits.SingleLine else TextFieldLineLimits.MultiLine(lines, 12),
    )
}

/** What a field is for. Only while it's empty, as screen readers say this instead of what is in it. */
fun Modifier.named(name: String, isEmpty: Boolean) = testTag(name).semantics { if (isEmpty) contentDescription = name }

@Composable
fun ErrorText(text: String?) {
    if (!text.isNullOrEmpty()) Small(text, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, tones.danger)
}

@Composable
fun Loading(modifier: Modifier = Modifier) = Box(modifier.fillMaxWidth().padding(40.dp), Alignment.Center) { CircularProgressIndicator(Modifier.size(26.dp), tones.accent, 2.5.dp) }

@Composable
fun Empty(title: String, text: String = "", mood: Mood? = null, icon: Symbol? = null, modifier: Modifier = Modifier) = Column(
    modifier.fillMaxWidth().padding(horizontal = 32.dp, vertical = 36.dp), Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally,
) {
    if (mood != null) Mascot(mood) else if (icon != null) Icon(icon, tones.muted, 40.dp)
    Text(title, Modifier.padding(top = 6.dp), style = type.titleLarge, textAlign = TextAlign.Center)
    if (text.isNotEmpty()) Text(text, Modifier.widthIn(max = 380.dp), tones.muted, textAlign = TextAlign.Center)
}

// Text with links.

/**
 * Android makes the area of a link larger than its text, so tapping what is next to it opens the link too. Here that is
 * often something else to tap, such as the name of a task.
 */
@Composable
private fun ExactLinks(content: @Composable () -> Unit) {
    val usual = LocalViewConfiguration.current
    val exact = remember(usual) { object : ViewConfiguration by usual { override val minimumTouchTargetSize = DpSize.Zero } }
    CompositionLocalProvider(LocalViewConfiguration provides exact, content)
}

@Composable
private fun linkStyle() = TextLinkStyles(SpanStyle(tones.accent, textDecoration = TextDecoration.Underline))

private fun AnnotatedString.Builder.appendLinked(text: String, style: TextLinkStyles, open: (String) -> Unit) {
    var end = 0
    for (range in linksIn(text)) {
        append(text, end, range.first)
        val url = text.substring(range)
        withLink(LinkAnnotation.Clickable(url, style) { open(url) }) { append(shortUrl(url)) }
        end = range.last + 1
    }
    append(text, end, text.length)
}

@Composable
fun Linked(text: String, modifier: Modifier = Modifier, color: Color = tones.text, style: TextStyle = LocalTextStyle.current, maxLines: Int = Int.MAX_VALUE, struck: Boolean = false) {
    val ui = ui
    val links = linkStyle()
    val shown = remember(text, links) { buildAnnotatedString { appendLinked(text, links, ui::link) } }
    ExactLinks { Text(shown, modifier, color, style = if (struck) style.copy(textDecoration = TextDecoration.LineThrough) else style, maxLines = maxLines, overflow = TextOverflow.Ellipsis) }
}

private fun AnnotatedString.Builder.appendInline(parts: List<Inline>, code: SpanStyle, links: TextLinkStyles, open: (String) -> Unit, taskAt: (String) -> Task?) {
    fun within(style: SpanStyle, inside: List<Inline>) = withStyle(style) { appendInline(inside, code, links, open, taskAt) }
    for (part in parts) when (part) {
        is Inline.Text -> append(part.text)
        is Inline.Code -> withStyle(code) { append(part.text) }
        is Inline.Bold -> within(SpanStyle(fontWeight = FontWeight.Bold), part.parts)
        is Inline.Italic -> within(SpanStyle(fontStyle = FontStyle.Italic), part.parts)
        is Inline.Struck -> within(SpanStyle(textDecoration = TextDecoration.LineThrough), part.parts)
        is Inline.Link -> withLink(LinkAnnotation.Clickable(part.url, links) { open(part.url) }) {
            val task = taskAt(part.url)
            if (task != null) withStyle(SpanStyle(textDecoration = if (task.isDone) TextDecoration.LineThrough else null)) { append(task.name) }
            else if (part.parts == null) append(shortUrl(part.url)) else appendInline(part.parts, code, links, open, taskAt)
        }
    }
}

private const val PILL = "pill"

/** The name of a task, in which links, Markdown and other tasks work. */
@Composable
fun TaskName(text: String, modifier: Modifier = Modifier, color: Color = tones.text, style: TextStyle = LocalTextStyle.current, maxLines: Int = Int.MAX_VALUE, struck: Boolean = false) {
    val look = if (struck) style.copy(textDecoration = TextDecoration.LineThrough) else style
    if (remember(text) { hasMarks(text) }) Marked(text, modifier, color, look, maxLines, isName = true)
    else Text(text, modifier, color, style = look, maxLines = maxLines, overflow = TextOverflow.Ellipsis)
}

/** Text within a line, in which addresses and Markdown work. Other tasks stand out, with the name that they have now. */
@Composable
private fun Marked(text: String, modifier: Modifier = Modifier, color: Color = tones.text, style: TextStyle = LocalTextStyle.current, maxLines: Int = Int.MAX_VALUE, isName: Boolean = false) {
    val ui = ui
    val tones = tones
    val links = linkStyle()
    val code = SpanStyle(fontFamily = FontFamily.Monospace, fontSize = 0.92.em, background = tones.hover)
    val state = state
    val others = if ("task=" in text) state else null
    val shown = remember(text, links, code, others) {
        fun taskAt(url: String) = Link.taskIn(url, ui.space.account.server)?.let(state::mentioned)
        buildAnnotatedString {
            fun add(part: Inline) {
                val id = (part as? Inline.Link)?.let { Link.taskIn(it.url, ui.space.account.server) } ?: return appendInline(listOf(part), code, links, ui::link, ::taskAt)
                // One that is gone is just text in a name.
                val task = state.mentioned(id)
                if (task == null && !isName) return appendInline(listOf(part), code, links, ui::link) { null }
                if (task == null) return appendInline((part as Inline.Link).parts ?: listOf(Inline.Text(shortUrl(part.url))), code, links, ui::link) { null }
                append("\u2009")
                val start = length
                val ink = if (task.isDone) tones.muted else lerp(tones.accent, tones.text, 0.25f)
                withLink(LinkAnnotation.Clickable((part as Inline.Link).url, TextLinkStyles(SpanStyle())) { ui.openTask(id) }) {
                    // Only takes the space. Fonts have it too low or too small, so it's drawn.
                    withStyle(SpanStyle(Color.Transparent)) { append(if (task.isDone) "●\u00a0" else "○\u00a0") }
                    withStyle(SpanStyle(ink, fontWeight = FontWeight.Medium, textDecoration = if (task.isDone) TextDecoration.LineThrough else null)) { append(task.name) }
                }
                addStringAnnotation(PILL, if (task.isDone) "done" else "", start, length)
                append("\u2009")
            }
            inlineOf(text).forEach(::add)
        }
    }
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
    val round = LocalStyle.current.round
    ExactLinks {
        Text(
            shown,
            modifier.drawBehind {
                val at = layout ?: return@drawBehind
                for (pill in shown.getStringAnnotations(PILL, 0, shown.length)) {
                    val end = minOf(pill.end, at.getLineEnd(at.lineCount - 1, true))
                    if (pill.start < end) highlight(at, pill.start, end, if (pill.item == "done") tones.hover else tones.accent.copy(0.14f), 7.dp.toPx() * round, 3.dp.toPx())
                    if (pill.start >= end) continue
                    val place = at.getBoundingBox(pill.start)
                    val size = at.layoutInput.style.fontSize.toPx()
                    val middle = Offset(place.center.x, at.getLineBaseline(at.getLineForOffset(pill.start)) - size * 0.355f)
                    if (pill.item == "done") drawCircle(tones.muted, size * 0.29f, middle) else drawCircle(lerp(tones.accent, tones.text, 0.25f), size * 0.25f, middle, style = Stroke(size * 0.1f))
                }
            },
            color, style = style, maxLines = maxLines, overflow = TextOverflow.Ellipsis, onTextLayout = { layout = it },
        )
    }
}

/** What someone wrote, with links and Markdown. [onToggle] gets the line of a checkbox. */
@Composable
fun Prose(text: String, modifier: Modifier = Modifier, onToggle: ((Int) -> Unit)? = null) = Column(modifier, Arrangement.spacedBy(3.dp)) {
    val tones = tones
    for (block in remember(text) { blocksOf(text) }) when (block) {
        is Block.Text -> Marked(block.text)
        is Block.Heading -> Marked(block.text, Modifier.padding(top = 5.dp).semantics { heading() }, style = if (block.level == 1) type.titleLarge else if (block.level == 2) type.titleMedium else type.titleSmall)
        is Block.Quote -> Row(Modifier.height(IntrinsicSize.Min).padding(vertical = 3.dp), Arrangement.spacedBy(10.dp)) {
            Box(Modifier.width(3.dp).fillMaxHeight().background(tones.line, CircleShape))
            Marked(block.text, color = tones.muted)
        }
        is Block.Code -> Box(Modifier.padding(vertical = 3.dp).fillMaxWidth().clip(shapes.small).background(tones.hover).horizontalScroll(rememberScrollState()).padding(11.dp, 9.dp)) {
            Text(block.text, fontFamily = FontFamily.Monospace, softWrap = false, style = type.bodySmall)
        }
        is Block.Rule -> Box(Modifier.padding(vertical = 6.dp)) { Line() }
        is Block.Item -> Row(Modifier.padding(start = (block.depth * 18).dp), Arrangement.spacedBy(9.dp)) {
            val done = block.done
            if (done == null) Text(block.marker, color = tones.muted)
            else Box(
                Modifier.padding(top = 2.dp).size(18.dp).clip(shapes.extraSmall).background(if (done) tones.accent else Color.Transparent).border(1.5.dp, if (done) tones.accent else tones.muted, shapes.extraSmall)
                    .then(if (onToggle != null) Modifier.toggleable(done, role = Role.Checkbox) { onToggle(block.line) }.semantics { contentDescription = plainOf(block.text) } else Modifier.semantics { contentDescription = if (done) "Done" else "Not done" }),
                Alignment.Center,
            ) { if (done) Icon(Symbol.Check, tones.onAccent, 13.dp) }
            Marked(block.text, Modifier.weight(1f), if (done == true) tones.muted else tones.text, style = if (done == true) LocalTextStyle.current.copy(textDecoration = TextDecoration.LineThrough) else LocalTextStyle.current)
        }
    }
}

// Pages.

/** What is left at both sides on a tablet, or a phone on its side. Longer lines are hard to follow. */
@Composable
fun sides(): Dp = ((LocalConfiguration.current.screenWidthDp - 720) / 2).coerceAtLeast(0).dp

/** Over those [sides] too. */
fun Modifier.across(sides: Dp) = layout { content, limits ->
    val extra = sides.roundToPx()
    val placed = content.measure(limits.copy(minWidth = limits.maxWidth + 2 * extra, maxWidth = limits.maxWidth + 2 * extra))
    layout(limits.maxWidth, placed.height) { placed.place(-extra, 0) }
}

/** Something at the top of a page that scrolls along, followed by its content. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PageFrame(
    title: String, modifier: Modifier = Modifier, subtitle: String = "", list: LazyListState = rememberLazyListState(), actions: @Composable RowScope.() -> Unit = {}, header: (@Composable () -> Unit)? = null,
    bottom: Dp = 110.dp, /** For when the title is part of the header. */ name: String = title, /** By pulling down. */ refreshes: Boolean = true,
    /** Stays below the bar at the top. */ pinned: (@Composable () -> Unit)? = null, content: LazyListScope.() -> Unit,
) {
    val ui = ui
    val tones = tones
    var refreshing by remember { mutableStateOf(false) }
    var refreshed by remember { mutableStateOf(false) }
    val scrolled by remember { derivedStateOf { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > 90 } }
    ToTop(list)
    Column(modifier.fillMaxSize().background(tones.background).statusBarsPadding()) {
        TopBar(if (scrolled) name else "", actions = actions)
        if (pinned != null) pinned() else if (scrolled) Line()
        val pull = rememberPullToRefreshState()
        val page = @Composable {
            LazyColumn(Modifier.fillMaxSize().imePadding(), list, contentPadding = PaddingValues(sides(), 0.dp, sides(), bottom)) {
                item("title") {
                    Column {
                        header?.invoke()
                        if (title.isNotEmpty()) Row(Modifier.padding(horizontal = 20.dp).padding(top = 2.dp, bottom = 10.dp).semantics(true) { heading() }, verticalAlignment = Alignment.Bottom) {
                            Text(title, Modifier.weight(1f, false), style = type.headlineMedium)
                            if (subtitle.isNotEmpty()) Small(subtitle, Modifier.padding(start = 9.dp, bottom = 4.dp), maxLines = 1)
                        }
                    }
                }
                content()
            }
        }
        if (!refreshes) Box(Modifier.weight(1f).clipToBounds()) { page() }
        else PullToRefreshBox(refreshing, {
            ui.launch {
                val before = ui.space.connection.value.loads
                refreshed = false
                refreshing = true
                ui.space.synchronize()
                if (ui.space.connection.value.loads > before) {
                    refreshed = true
                    // For as long as it jumps.
                    delay(700)
                }
                refreshing = false
                // It's out of sight then.
                delay(400)
                refreshed = false
            }
        // The face slides out from under the bar, but its confetti flies over that.
        }, Modifier.weight(1f).then(if (refreshing && refreshed) Modifier else Modifier.clipToBounds()), pull, indicator = { Wobbling({ pull.distanceFraction }, refreshing, refreshed, Modifier.align(Alignment.TopCenter)) }) { page() }
    }
}

private const val NEAR = 8

/** Tapping the tab of the page that is open goes back to the top. */
@Composable
fun ToTop(list: LazyListState) {
    val ui = ui
    val start = remember { ui.tops }
    LaunchedEffect(ui.tops) {
        if (ui.tops == start) return@LaunchedEffect
        // From far away, only the last part is worth showing.
        if (list.firstVisibleItemIndex > NEAR) list.scrollToItem(NEAR)
        list.animateScrollToItem(0)
    }
}

@Composable
fun TopBar(title: String = "", onBack: (() -> Unit)? = null, actions: @Composable RowScope.() -> Unit = {}) {
    val ui = ui
    Row(Modifier.fillMaxWidth().height(50.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        if (onBack != null || (ui.stack.size > 1 && ui.page !in TABS)) IconButton(Symbol.Left, "Back", color = tones.text) { (onBack ?: ui::back)() } else Spacer(Modifier.width(14.dp))
        Text(title, Modifier.weight(1f).semantics { if (title.isNotEmpty()) heading() }, style = type.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        actions()
    }
}

/** A form or other page that isn't made of tasks. */
@Composable
fun FormPage(title: String, actions: @Composable RowScope.() -> Unit = {}, pinned: (@Composable () -> Unit)? = null, content: @Composable ColumnScope.() -> Unit) = PageFrame(title, refreshes = false, actions = actions, bottom = 40.dp, pinned = pinned) {
    item("form") { Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp), Arrangement.spacedBy(6.dp), content = content) }
}

/** A titled part of a form. */
@Composable
fun Part(title: String, icon: Symbol? = null, about: String? = null, content: @Composable ColumnScope.() -> Unit) = Column(Modifier.fillMaxWidth().padding(top = 14.dp, bottom = 8.dp), Arrangement.spacedBy(6.dp)) {
    Row(Modifier.semantics(true) { heading() }, Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
        if (icon != null) Icon(icon, tones.accent, 20.dp)
        Text(title, style = type.titleMedium)
    }
    if (about != null) Text(about, color = tones.muted)
    content()
}

@Composable
fun Modifier.pressable(onLongClick: (() -> Unit)? = null, onClick: () -> Unit): Modifier = combinedClickable(onLongClick = onLongClick, onClick = onClick)
