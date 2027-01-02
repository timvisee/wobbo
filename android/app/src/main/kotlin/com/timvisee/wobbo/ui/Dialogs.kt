// Changing projects and labels, sharing them, and templates.

package com.timvisee.wobbo.ui

import androidx.compose.ui.semantics.heading
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.graphics.Color
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.timvisee.wobbo.core.*
import com.timvisee.wobbo.data.ApiError
import com.timvisee.wobbo.data.newId
import com.timvisee.wobbo.data.sectionsOf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import java.io.ByteArrayOutputStream

private val formPadding = Modifier.padding(sheetPadding).padding(bottom = 18.dp)

fun Ui.editProject(project: Project? = null) = sheet(if (project != null) "Edit project" else "New project", project = { project?.id }) { close ->
    var name by remember { mutableStateOf(project?.name.orEmpty()) }
    var color by remember { mutableStateOf(project?.color ?: COLORS.keys.drop(1).random()) }
    var layout by remember { mutableStateOf(project?.layout ?: "list") }
    val owner = project == null || project.ownerId == state.me
    val together = project != null && !project.isInbox && state.membersOf(project.id).size > 1
    /** Whether they can change it for everyone. */
    val allowed = owner || project.membersEdit
    var onlyMe by remember { mutableStateOf(together && (!allowed || project.ownName != null || project.ownColor != null)) }
    var others by remember { mutableStateOf(project?.membersEdit == true) }
    fun save() {
        val typed = name.trim()
        if (typed.isEmpty()) return
        if (project != null) {
            // Only what they changed, as others can change the rest meanwhile.
            val isNamed = typed != if (onlyMe) project.name else project.nameForAll
            val isColored = color != if (onlyMe) project.color else project.colorForAll
            val named = buildMap {
                if (layout != project.layout) putAll(jsonOf("layout" to layout))
                if (isNamed) putAll(if (onlyMe) jsonOf("own_name" to typed.takeIf { it != project.nameForAll }) else jsonOf("name" to typed))
                if (isColored) putAll(if (onlyMe) jsonOf("own_color" to color.takeIf { it != project.colorForAll }) else jsonOf("color" to color))
            }
            // Or they wouldn't see what they just changed.
            val plain = if (!onlyMe && (project.ownName != null || project.ownColor != null)) jsonOf("own_name" to null, "own_color" to null) else emptyMap()
            val open = if (owner && together && others != project.membersEdit) jsonOf("members_edit" to others) else emptyMap()
            val input = named + plain + open
            if (input.isNotEmpty()) actions.update(project, JsonObject(input))
        }
        val id = project?.id ?: actions.addProject(typed, color, layout)
        close()
        openProject(id)
    }
    Column(formPadding, Arrangement.spacedBy(14.dp)) {
        Field(name, { name = it }, label = "Name", max = 120, focus = project == null, onDone = ::save)
        ColorPicker(color) { color = it ?: "gray" }
        if (together) {
            if (allowed) Select("Name and color", listOf(false to "For everyone", true to "Only for me"), onlyMe) {
                onlyMe = it
                name = if (it) project.name else project.nameForAll
                color = if (it) project.color else project.colorForAll
            }
            if (onlyMe) {
                val different = name.trim() != project.nameForAll || color != project.colorForAll
                Small("Only you see this name and color." + if (different) " Others see “${project.nameForAll}”." else "")
                if (different) TextLink("Use the same") { name = project.nameForAll; color = project.colorForAll }
            }
            if (owner) Toggle("Others can change the name, color and look", checked = others) { others = it }
        }
        LayoutPicker(layout) { layout = it }
        Button(if (project != null) "Save" else "Create project", Modifier.fillMaxWidth(), Weight.Primary, enabled = name.isNotBlank(), onClick = ::save)
        if (project == null && state.uses(Feature.Templates)) TextLink("Use a template…") { close(); useTemplate() }
    }
}

/** What can be done with a label, after holding it. */
fun Ui.labelMenu(name: String) = sheet("@$name") { close ->
    val saved = state.label(name)
    Item("Add task", Symbol.Plus) { close(); addTask(Defaults(labels = listOf(name))) }
    Item(if (saved?.favorite == true) "Remove from favorites" else "Add to favorites", Symbol.Star, fill = saved?.favorite == true) { close(); actions.saveLabel(Label(name, saved?.color ?: "gray", saved?.favorite != true), name) }
    Item("Edit", Symbol.Edit) { close(); editLabel(name) }
    Sep()
    Item("Delete", Symbol.Trash, danger = true) { close(); askDeleteLabel(name) }
}

/** The pages that have something to choose after holding them. */
val WITH_MENU = setOf("/inbox", "/today", "/upcoming", "/trash")

/** The same as a right click on a page on the website. */
fun Ui.pageMenu(path: String, title: String) = sheet(title) { close ->
    if (path == "/trash") return@sheet Item("Empty trash", Symbol.Trash, danger = true) { close(); emptyTrash() }
    Item("Add task${if (path == "/today") " for today" else if (path == "/upcoming") " for tomorrow" else ""}", Symbol.Plus) {
        close()
        addTask(if (path == "/inbox") Defaults(projectId = current.data.projects.find { it.isInbox }?.id) else Defaults(dueDate = if (path == "/today") current.today else addDays(current.today, 1)))
    }
    if (path == "/today" && state.uses(Feature.Plan)) Item("Plan my day", Symbol.Sun) { close(); open("/plan") }
    if (state.settings.home != path.drop(1)) Item("Use as start page", Symbol.Home) { close(); actions.updateSettings("home" to path.drop(1)) }
}

fun Ui.emptyTrash(done: () -> Unit = {}) =
    ask("Empty the trash?", "Everything in it is deleted for good, also what others deleted in projects you share. This can’t be undone.", "Empty trash") { ask("DELETE", "/trash") { done() } }

fun Ui.editLabel(previous: String? = null) = sheet(if (previous != null) "Edit label" else "New label") { close ->
    val saved = remember { previous?.let(current::label) }
    var name by remember { mutableStateOf(previous.orEmpty()) }
    var color by remember { mutableStateOf(saved?.color ?: "gray") }
    var favorite by remember { mutableStateOf(saved?.favorite ?: false) }
    val clean = cleanLabel(name)
    val exists = previous == null && state.data.labels.any { it.name == clean }
    // The server puts both together then.
    val joins = previous != null && clean != previous && clean in state.labels
    fun save() {
        if (clean.isEmpty() || exists) return
        // Those of the other one stay.
        val other = current.label(clean).takeIf { joins }
        actions.saveLabel(Label(clean, other?.color ?: color, other?.favorite ?: favorite), previous)
        close()
        if (previous != null && page == labelPath(previous) && clean != previous) {
            stack[stack.lastIndex] = labelPath(clean)
        }
    }
    Column(formPadding, Arrangement.spacedBy(14.dp)) {
        Field(name, { name = it }, label = "Name", max = 60, focus = previous == null, sentences = false, onDone = ::save)
        if (exists) ErrorText("You have a label with this name already")
        if (joins) Text("You already have “$clean”. All tasks with “$previous” get that label instead, also for others in projects you share. This can’t be undone.")
        else if (previous != null && clean != previous) Small("Renames it on all tasks, also for others in projects you share.")
        // The other one keeps its own.
        if (!joins) {
            ColorPicker(color) { color = it ?: "gray" }
            Toggle("Show in favorites", checked = favorite) { favorite = it }
        }
        Button(if (joins) "Join labels" else if (previous != null) "Save" else "Create label", Modifier.fillMaxWidth(), Weight.Primary, enabled = clean.isNotEmpty() && !exists, onClick = ::save)
        if (previous != null) Button("Delete label", Modifier.fillMaxWidth(), Weight.Danger, Symbol.Trash) { close(); askDeleteLabel(previous) }
    }
}
fun labelPath(name: String) = "/label/${Uri.encode(name)}"
fun Ui.askDeleteLabel(name: String) = ask("Delete the label ${quoted(name)}?", "It is taken off all tasks, also for others in projects you share.", "Delete label") {
    actions.deleteLabel(name)
    leave(labelPath(name))
}

// The look of a project.

private const val MAX_SIDE = 1600
private const val MAX_BYTES = 600_000

/** For Android 8, which doesn't turn pictures the right way up by itself. */
private fun Ui.decodeOld(uri: Uri): Bitmap {
    fun <T> read(block: (java.io.InputStream) -> T): T = context.contentResolver.openInputStream(uri)!!.use(block)
    val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    read { BitmapFactory.decodeStream(it, null, size) }
    val side = maxOf(size.outWidth, size.outHeight)
    // Only divides by powers of two, the rest is done below.
    val bitmap = read { BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inSampleSize = Integer.highestOneBit((side / MAX_SIDE).coerceAtLeast(1)) }) }!!
    val turn = when (read { ExifInterface(it) }.getAttributeInt(ExifInterface.TAG_ORIENTATION, 1)) {
        ExifInterface.ORIENTATION_ROTATE_90 -> 90f
        ExifInterface.ORIENTATION_ROTATE_180 -> 180f
        ExifInterface.ORIENTATION_ROTATE_270 -> 270f
        else -> 0f
    }
    val scale = (MAX_SIDE.toFloat() / maxOf(bitmap.width, bitmap.height)).coerceAtMost(1f)
    return Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, Matrix().apply { postScale(scale, scale); postRotate(turn) }, true)
}

/** Make a picture small enough to send. */
private fun Ui.shrink(uri: Uri): ByteArray? = runCatching {
    val bitmap = if (Build.VERSION.SDK_INT >= 28) ImageDecoder.decodeBitmap(ImageDecoder.createSource(context.contentResolver, uri)) { decoder, info, _ ->
        decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        val scale = MAX_SIDE.toFloat() / maxOf(info.size.width, info.size.height)
        if (scale < 1) decoder.setTargetSize((info.size.width * scale).toInt().coerceAtLeast(1), (info.size.height * scale).toInt().coerceAtLeast(1))
    } else decodeOld(uri)
    listOf(82, 70, 55, 40, 25).firstNotNullOfOrNull { quality -> ByteArrayOutputStream().also { bitmap.compress(Bitmap.CompressFormat.JPEG, quality, it) }.toByteArray().takeIf { it.size <= MAX_BYTES } }
}.getOrNull()

/** All drawings, by what they are about. */
private fun Ui.browseHeaders(color: Color, chosen: String?, onPick: (String) -> Unit) = sheet("Headers", full = true) { close ->
    var text by remember { mutableStateOf("") }
    val found = remember(text) { HEADERS.values.filter { it.fits(text) }.groupBy { it.group } }
    Column(Modifier.padding(sheetPadding).padding(bottom = 18.dp), Arrangement.spacedBy(10.dp)) {
        Field(text, { text = it }, hint = "Find a header, such as “garden”", sentences = false)
        for ((group, headers) in found) {
            Text(group, Modifier.padding(top = 6.dp), style = type.titleSmall)
            for (pair in headers.chunked(2)) Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                for (header in pair) key(header.name) {
                    val picked = header.name == chosen
                    // Each has a lot of shapes, so only once it's in view.
                    var seen by remember { mutableStateOf(false) }
                    Column(Modifier.weight(1f).onGloballyPositioned { if (!seen && !it.boundsInRoot().isEmpty) seen = true }.clip(shapes.medium).selectable(picked, role = Role.RadioButton) { onPick(header.name); close() }, Arrangement.spacedBy(4.dp)) {
                        Box(Modifier.fillMaxWidth().height(62.dp).clip(shapes.medium).background(tones.hover).border(if (picked) 2.5.dp else 1.dp, if (picked) tones.accent else tones.line, shapes.medium)) { if (seen) HeaderArt(header.name, color, modifier = Modifier.fillMaxSize()) }
                        Small(header.title, Modifier.padding(horizontal = 3.dp))
                    }
                }
                if (pair.size == 1) Spacer(Modifier.weight(1f))
            }
        }
        if (found.isEmpty()) Small("Nothing found. You can also choose a picture of your own.")
    }
}

/** Reading them takes a moment, and so does finding out which ones this phone can show. */
private var allEmoji: List<EmojiGroup>? = null

private fun readAllEmoji(context: android.content.Context): List<EmojiGroup> = allEmoji ?: run {
    val paint = android.graphics.Paint()
    readEmoji(context.assets.open("emoji.txt").use { it.readBytes() }.decodeToString(), paint::hasGlyph).also { allEmoji = it }
}

/** Any emoji, to look through or find by name. */
fun Ui.pickEmoji(chosen: String?, onPick: (String) -> Unit) = sheet("Emoji", full = true) { close ->
    var text by remember { mutableStateOf("") }
    val groups by produceState(allEmoji) { value = withContext(Dispatchers.IO) { readAllEmoji(context) } }
    val shown = remember(text, groups) {
        val all = groups ?: return@remember null
        if (text.isBlank()) all else listOf(EmojiGroup("Found", searchEmoji(all, text))).filter { it.emoji.isNotEmpty() }
    }
    fun pick(emoji: String) {
        close()
        onPick(emoji)
    }
    Column(Modifier.padding(sheetPadding)) {
        Field(text, { text = it }, Modifier.padding(bottom = 8.dp), hint = "Find an emoji", sentences = false) { shown?.firstOrNull()?.emoji?.firstOrNull()?.let { pick(it.emoji) } }
        if (shown == null) Loading()
        else if (shown.isEmpty()) Small("Nothing found. Try another word, or type an emoji with your keyboard.", Modifier.padding(vertical = 14.dp))
        // There are almost two thousand.
        else LazyVerticalGrid(GridCells.Adaptive(44.dp), Modifier.fillMaxWidth().height((LocalConfiguration.current.screenHeightDp * 0.62f).dp), contentPadding = PaddingValues(bottom = 20.dp)) {
            for (group in shown) {
                item(group.name, { GridItemSpan(maxLineSpan) }) { Text(group.name, Modifier.padding(top = 12.dp, bottom = 5.dp).semantics { heading() }, style = type.titleSmall) }
                items(group.emoji, { "${group.name} ${it.emoji}" }) { each ->
                    Box(
                        Modifier.height(46.dp).clip(shapes.medium).background(if (each.emoji == chosen) tones.accentSoft else androidx.compose.ui.graphics.Color.Transparent).selectable(each.emoji == chosen, role = Role.RadioButton) { pick(each.emoji) }.semantics { contentDescription = each.name },
                        Alignment.Center,
                    ) { Text(each.emoji, fontSize = 25.sp) }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
fun Ui.editLook(id: String) = sheet("Look", full = true, project = { id }) { close ->
    val project = state.project(id) ?: return@sheet close()
    var look by remember { mutableStateOf(project.look ?: Look()) }
    /** As it was when this opened. */
    val opened = remember { project }
    val together = !project.isInbox && state.membersOf(id).size > 1
    /** Whether they can change it for everyone. */
    val allowed = project.ownerId == state.me || project.membersEdit
    var onlyMe by remember { mutableStateOf(together && (!allowed || project.ownLook)) }
    /** Without what doesn't matter. */
    fun cleaned(look: Look): Look? {
        val own = look.header == "image" && look.image != null
        return if (look.isPlain) null else look.copy(image = look.image.takeIf { own }, position = if (own) look.position ?: 50 else 0)
    }
    fun Project.seen(me: Boolean) = (if (me) look else lookForAll)?.let(::cleaned)
    var bytes by remember { mutableStateOf<ByteArray?>(null) }
    /** The picture that `bytes` is of. */
    var picked by remember { mutableStateOf<String?>(null) }
    var problem by remember { mutableStateOf("") }
    val existing = picture(id, look.image.takeIf { it != picked })
    val picture: ImageBitmap? = remember(bytes, existing, look.image == picked) { bytes?.takeIf { look.image == picked }?.let { BitmapFactory.decodeByteArray(it, 0, it.size)?.asImageBitmap() } ?: existing }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) launch {
            val small = withContext(Dispatchers.IO) { shrink(uri) }
            problem = if (small == null) "That picture can’t be used. Try another one." else ""
            if (small != null) {
                bytes = small
                picked = newId()
                look = look.copy(header = "image", image = picked, position = 50)
            }
        }
    }
    val page = tones
    Column(formPadding, Arrangement.spacedBy(12.dp)) {
        // What it's going to look like.
        val sample = remember(page, look.tint) { Tones(page.palette.tinted(look.tint)) }
        Surface(sample) {
            Column(Modifier.fillMaxWidth().clip(shapes.large).background(sample.background).border(1.dp, sample.line, shapes.large)) {
                if (look.hasHeader) LookHeader(look, project.color, picture, Modifier.fillMaxWidth().height(84.dp))
                Column(Modifier.padding(14.dp), Arrangement.spacedBy(8.dp)) {
                    Text("${look.emoji?.let { "$it " }.orEmpty()}${project.name}", style = type.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    for (text in listOf("Something to do", "Something else")) Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(17.dp).border(1.6.dp, sample.priority(4), androidx.compose.foundation.shape.CircleShape))
                        Text(text)
                    }
                }
            }
        }
        Text("Header", style = type.titleSmall)
        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            @Composable
            fun Tile(name: String, chosen: Boolean, onClick: () -> Unit, content: @Composable () -> Unit) = Box(
                Modifier.size(92.dp, 54.dp).clip(shapes.medium).background(tones.hover).border(if (chosen) 2.5.dp else 1.dp, if (chosen) tones.accent else tones.line, shapes.medium).selectable(chosen, role = Role.RadioButton, onClick = onClick).semantics { contentDescription = name },
                Alignment.Center,
            ) { content() }
            Tile("None", look.header == null, { look = look.copy(header = null) }) { Small("None") }
            if (state.user?.demoUntil == null) Tile("Choose a picture", false, { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }) { Icon(Symbol.Upload, tones.muted) }
            Tile("More headers", false, { browseHeaders(colorNamed(look.tint ?: project.color), look.header) { look = look.copy(header = it) } }) {
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) { Icon(Symbol.Plus, tones.muted, size = 16.dp); Small("More") }
            }
            if (look.image != null) Tile("Your picture", look.header == "image", { look = look.copy(header = "image") }) { LookHeader(look.copy(header = "image"), project.color, picture, Modifier.fillMaxSize()) }
            for (name in listOfNotNull(look.header?.takeIf { it in HEADERS && it !in SOME_HEADERS }) + SOME_HEADERS) Tile(HEADERS.getValue(name).title, look.header == name, { look = look.copy(header = name) }) { HeaderArt(name, colorNamed(look.tint ?: project.color), modifier = Modifier.fillMaxSize()) }
        }
        ErrorText(problem)
        if (look.header == "image") Column {
            Small("Which part to show")
            Slider((look.position ?: 50).toFloat(), { look = look.copy(position = it.toInt()) }, Modifier.semantics { contentDescription = "Which part to show" }, valueRange = 0f..100f)
        }
        Text("Background", style = type.titleSmall)
        ColorPicker(look.tint, plain = true) { look = look.copy(tint = it) }
        Text("Emoji", style = type.titleSmall)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            for (emoji in listOf<String?>(null) + EMOJI + listOfNotNull(look.emoji?.takeIf { it !in EMOJI })) Box(
                Modifier.size(42.dp).clip(shapes.medium).background(if (look.emoji == emoji) tones.accentSoft else tones.background).selectable(look.emoji == emoji, role = Role.RadioButton) { look = look.copy(emoji = emoji) }.semantics { contentDescription = emoji ?: "No emoji" },
                Alignment.Center,
            ) { if (emoji == null) Dot(colorNamed(project.color), 11.dp) else Text(emoji, fontSize = 20.sp) }
            Box(
                Modifier.size(42.dp).clip(shapes.medium).border(1.dp, tones.line, shapes.medium).clickable(role = Role.Button) { pickEmoji(look.emoji) { look = look.copy(emoji = it) } }.semantics { contentDescription = "All emoji" },
                Alignment.Center,
            ) { Icon(Symbol.Plus, tones.muted, size = 18.dp) }
        }
        if (together) {
            if (allowed) Select("Show this to", listOf(false to "Everyone", true to "Only me"), onlyMe) {
                // What they changed already is for whom they choose now.
                if (cleaned(look) == opened.seen(onlyMe)) look = opened.seen(it) ?: Look()
                onlyMe = it
            }
            Small(if (onlyMe) "Only you see this look." else "Everyone in this project sees this, except those who chose their own.")
            if (onlyMe && cleaned(look) != project.lookForAll) TextLink("Use the same as others") { look = project.lookForAll ?: Look() }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            Button("Save", kind = Weight.Primary) {
                val next = mergeLook(opened.seen(onlyMe), cleaned(look), project.seen(onlyMe))
                close()
                if (next != project.seen(onlyMe) || (!onlyMe && project.ownLook)) {
                    // Going back to the picture of the others can be done without the new one.
                    val added = bytes.takeIf { next?.image != null && next.image == picked }
                    if (added != null) launch { space.keepPicture(next!!.image!!, added) }
                    actions.setLook(project, next, onlyMe, added)
                }
            }
            if (!look.isPlain) Button("Back to plain", kind = Weight.Quiet) { look = look.copy(tint = null, header = null, emoji = null) }
        }
    }
}

// Sharing.

/** Something that is only on the server. The last of these is loaded again after changes. */
class Remote<T>(val value: T?, val error: String, val reload: () -> Unit)

@Composable
fun <T> remote(path: String, type: KSerializer<T>): Remote<T> {
    val ui = ui
    var times by remember { mutableIntStateOf(0) }
    var value by remember(path) { mutableStateOf<T?>(null) }
    var error by remember(path) { mutableStateOf("") }
    LaunchedEffect(path, times) {
        try {
            value = ui.space.api.get(path, type)
            error = ""
        } catch (failure: ApiError) {
            error = if (failure.isUnreachable) "You need a connection for this" else failure.message
        }
    }
    return Remote(value, error) { times++ }
}

/** Do something on the server, that needs a connection. */
fun Ui.ask(method: String, path: String, body: JsonObject? = null, refused: ((String) -> Unit)? = null, done: suspend (JsonObject) -> Unit = {}) = launch {
    val result = if (refused != null) space.request(method, path, body, refused) else space.request(method, path, body)
    if (result != null) done(result as? JsonObject ?: JsonObject(emptyMap()))
}

fun Ui.shareProject(id: String) = sheet(current.project(id)?.let { "Share “${it.name}”" }, full = true, project = { id }) { close ->
    val state = state
    val project = state.project(id) ?: return@sheet close()
    val owner = project.ownerId == state.me
    val members = state.membersOf(id)
    var links by remember { mutableStateOf(false) }
    Column(formPadding, Arrangement.spacedBy(12.dp)) {
        if (owner) Choices(listOf(false to "People", true to "Guest links"), links) { links = it }
        if (links) return@Column GuestLinks(project)
        if (owner) {
            var email by remember { mutableStateOf("") }
            fun add(address: String, name: String) = ask("POST", "/projects/$id/members", jsonOf("email" to address)) { tell("Shared with $name"); if (address == email) email = "" }
            Row(horizontalArrangement = Arrangement.spacedBy(9.dp), verticalAlignment = Alignment.CenterVertically) {
                Field(email, { email = it }, Modifier.weight(1f), hint = "Email address", type = KeyboardType.Email) { if (email.isNotBlank()) add(email.trim(), email.trim()) }
                Button("Add", kind = Weight.Primary, enabled = email.isNotBlank()) { add(email.trim(), email.trim()) }
            }
            // People from other projects, who are likely to be meant again.
            val known = state.data.members.values.flatten().distinctBy { it.id }.filter { other -> members.none { it.id == other.id } }.take(6)
            if (known.isNotEmpty()) Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(7.dp)) {
                for (member in known) Pill(member.name, lead = { Avatar(member.id, member.name, 21.dp) }, about = "Add") { add(member.email, member.name) }
            }
            Invites("/projects/$id/invites")
        }
        var query by remember { mutableStateOf("") }
        if (members.size > MANY) Field(query, { query = it }, hint = "Find someone among ${members.size} people", icon = Symbol.Search)
        for (member in findPeople(members, query)) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Avatar(member.id, member.name, 32.dp)
            Column(Modifier.weight(1f).padding(vertical = 5.dp)) {
                Text(member.name, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Small(member.email, maxLines = 1)
            }
            if (member.id == project.ownerId) Small("Owner")
            else if (owner) IconButton(Symbol.More, "Actions for ${member.name}") { memberMenu(project, member) }
        }
        if (!owner) Small("Only ${members.find { it.id == project.ownerId }?.name ?: "the owner"} can add people and create guest links, as the owner of this project.")
    }
}

/** What the owner can do with someone else. */
private fun Ui.memberMenu(project: Project, member: Member) = sheet(member.name, project = { project.id }) { close ->
    if (!member.disabled) Item("Make owner…", Symbol.User) {
        close()
        ask("Make ${member.name} the owner of ${quoted(project.name)}?", "You stay in the project, but only ${member.name} can share, archive or delete it then, and make you the owner again. Guest links and invite links keep working.", "Make owner") {
            ask("PUT", "/projects/${project.id}/owner", jsonOf("user_id" to member.id)) { tell("${member.name} is the owner now") }
        }
    }
    Item("Remove from project…", Symbol.Close, danger = true) {
        close()
        ask("Remove ${member.name} from ${quoted(project.name)}?", "Their tasks stay in the project, without them.", "Remove ${member.name}") { actions.removeMember(project, member.id) }
    }
}

@Serializable
private data class Invite(val token: String, val expiresAt: Long, val maxUses: Int = 1, val uses: Int = 0)
private val invites = ListSerializer(Invite.serializer())
private const val DAY_MS = 86_400_000L

@Composable
fun LinkRow(link: String, name: String, end: @Composable RowScope.() -> Unit = {}) {
    val ui = ui
    Row(Modifier.fillMaxWidth().clip(shapes.medium).background(tones.hover).clickable(onClickLabel = "Copy") { ui.copy(link, "$name copied") }.padding(start = 13.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(link.substringAfter("://"), Modifier.weight(1f).padding(vertical = 13.dp), style = type.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        IconButton(Symbol.Copy, "Copy", size = 18.dp) { ui.copy(link, "$name copied") }
        IconButton(Symbol.Share, "Share", size = 18.dp) { ui.share(link) }
        end()
    }
}

@Composable
private fun Invites(path: String) {
    val ui = ui
    val state = state
    val list = remote(path, invites)
    var adding by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var period by remember { mutableLongStateOf(7 * DAY_MS) }
    var uses by remember { mutableStateOf("1") }
    var email by remember { mutableStateOf("") }
    if (!adding) TextLink("Create an invite link") { adding = true }
    else Column(Modifier.fillMaxWidth().clip(shapes.large).background(tones.row).padding(14.dp), Arrangement.spacedBy(9.dp)) {
        Small(if (state.user?.isAdmin == true) "Whoever opens the link can create an account if they have none." else "The link is only for people who already have an account.")
        Select("Expires", listOf(DAY_MS / 24 to "In 1 hour", DAY_MS to "In 1 day", 7 * DAY_MS to "In 7 days", 30 * DAY_MS to "In 30 days"), period) { period = it }
        Field(uses, { uses = it }, label = "Number of uses", max = 4, type = KeyboardType.Number, clean = { it.filter(Char::isDigit) })
        if (state.data.server.mail) Field(email, { email = it }, label = "Send it by email", hint = "Optional, you can also share the link", type = KeyboardType.Email)
        Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            Button(if (email.isNotBlank()) "Create and send link" else "Create link", kind = Weight.Primary, enabled = (uses.toIntOrNull() ?: 0) in 1..1000, busy = busy) {
                // A second tap can come before the button knows.
                if (busy) return@Button
                val to = email.trim()
                busy = true
                ui.ask("POST", path, jsonOf("expires_at" to System.currentTimeMillis() + period, "max_uses" to uses.toInt()) + if (to.isNotEmpty()) jsonOf("email" to to) else JsonObject(emptyMap())) { made ->
                    val problem = made["mail_error"].text
                    if (problem != null) ui.space.tell("The link is ready, but the email wasn’t sent. $problem", error = true) else if (to.isNotEmpty()) ui.tell("Sent to $to")
                    adding = false
                    email = ""
                    list.reload()
                }.invokeOnCompletion { busy = false }
            }
            Button("Cancel", kind = Weight.Quiet) { adding = false }
        }
    }
    ErrorText(list.error)
    for (invite in list.value.orEmpty()) Column {
        LinkRow("${ui.space.account.server}/invite/${invite.token}", "Invite link") {
            IconButton(Symbol.Trash, "Revoke invite", size = 18.dp) {
                ui.ask("Revoke this invite?", "Whoever still has the link can’t use it anymore.", "Revoke invite") { ui.ask("DELETE", "/invites/${invite.token}") { list.reload() } }
            }
        }
        Small("${if (invite.maxUses == 1) "Works once" else "Used ${invite.uses} of ${invite.maxUses} times"} · Expires ${formatMoment(invite.expiresAt)}", Modifier.padding(4.dp))
    }
}

@Serializable
private data class Can(val view: Boolean = false, val add: Boolean = false, val change: Boolean = false, val complete: Boolean = false, val clear: Boolean = false, val done: Boolean = false) {
    fun same(other: Can) = if (view || other.view) this == other else copy(done = true) == other.copy(done = true)
}
@Serializable
private data class GuestLink(
    val id: String, val token: String = "", val name: String = "", val can: Can = Can(), val hasPassword: Boolean = false, val enabled: Boolean = true, val expiresAt: Long? = null, val lastUsedAt: Long? = null,
) {
    val expired get() = expiresAt != null && expiresAt < System.currentTimeMillis()
}
private val guestLinks = ListSerializer(GuestLink.serializer())

private class LinkPreset(val name: String, val icon: Symbol, val text: String, val can: Can)
private val LINK_PRESETS = listOf(
    LinkPreset("Look only", Symbol.List, "See tasks", Can(view = true, done = true)),
    LinkPreset("Shopping list", Symbol.Check, "Add and check off", Can(view = true, add = true, complete = true, done = true)),
    LinkPreset("Drop box", Symbol.Inbox, "Add without seeing", Can(add = true, done = true)),
    LinkPreset("Everything", Symbol.Edit, "Also change and clean up", Can(true, true, true, true, true, true)),
)

private fun allowed(can: Can): String {
    if (!can.view) return "Only add tasks, without seeing any"
    val words = listOfNotNull("See", "add".takeIf { can.add }, "check off".takeIf { can.complete }, "change".takeIf { can.change }, "delete checked off".takeIf { can.clear })
    return (if (words.size < 2) words[0] else "${words.dropLast(1).joinToString(", ")} and ${words.last()}") + " tasks" + if (can.done) "" else ", without those checked off"
}

/** Links that let people without an account use a project. */
@Composable
private fun GuestLinks(project: Project) {
    val ui = ui
    val state = state
    val list = remote("/projects/${project.id}/links", guestLinks)
    Small("For people without an account. Whoever has the link can use this project within the limits you choose.")
    ErrorText(list.error)
    if (list.value == null && list.error.isEmpty()) Loading()
    for (link in list.value.orEmpty()) Column(Modifier.fillMaxWidth().clip(shapes.large).background(tones.row).padding(start = 14.dp, end = 4.dp, top = 6.dp, bottom = 10.dp), Arrangement.spacedBy(3.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(link.name, Modifier.weight(1f), style = type.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Switch(link.enabled, { on -> ui.ask("PATCH", "/links/${link.id}", jsonOf("enabled" to on)) { list.reload() } }, Modifier.semantics { contentDescription = "${link.name} works" })
            IconButton(Symbol.Edit, "Edit ${link.name}", size = 18.dp) { ui.editGuestLink(project, link, list.reload) }
            IconButton(Symbol.Trash, "Delete ${link.name}", size = 18.dp) {
                ui.ask("Delete the link ${quoted(link.name)}?", "It stops working for everyone who has it.", "Delete link") { ui.ask("DELETE", "/links/${link.id}") { list.reload() } }
            }
        }
        Small(allowed(link.can))
        Small(listOfNotNull(
            "Turned off".takeIf { !link.enabled }, "Password".takeIf { link.hasPassword }, link.expiresAt?.let { "${if (link.expired) "Expired" else "Expires"} ${formatMoment(it)}" },
            link.lastUsedAt?.let { "Last used ${inText(localDate(it), state.today)}" } ?: "Not used yet",
        ).joinToString(" · "))
        if (link.enabled && !link.expired) Box(Modifier.padding(top = 5.dp, end = 10.dp)) { LinkRow("${ui.space.account.server}/shared/${link.token}", "Guest link") }
    }
    if (state.data.server.guestLinks) Button("New guest link", icon = Symbol.Plus) { ui.editGuestLink(project, null, list.reload) }
    else Small("Guest links are turned off on this server, so these don’t work now.")
}

private fun Ui.editGuestLink(project: Project, link: GuestLink?, done: () -> Unit) = sheet(if (link != null) "Edit “${link.name}”" else "New guest link", full = true, project = { project.id }) { close ->
    var can by remember { mutableStateOf(link?.can ?: LINK_PRESETS[1].can) }
    var name by remember { mutableStateOf(link?.name.orEmpty()) }
    var period by remember { mutableLongStateOf(if (link?.expiresAt != null) -1 else 0) }
    var protect by remember { mutableStateOf(link?.hasPassword ?: false) }
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    val preset = LINK_PRESETS.find { it.can.same(can) }
    Column(formPadding, Arrangement.spacedBy(8.dp)) {
        for (row in LINK_PRESETS.chunked(2)) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (option in row) Column(
                Modifier.weight(1f).clip(shapes.medium).background(if (option === preset) tones.accentSoft else tones.hover).border(1.5.dp, if (option === preset) tones.accent else Color.Transparent, shapes.medium).selectable(option === preset, role = Role.RadioButton) { can = option.can }.padding(12.dp),
            ) {
                Icon(option.icon, tones.accent, 19.dp)
                Text(option.name, style = type.titleSmall)
                Small(option.text)
            }
        }
        Text("People with the link can", Modifier.padding(top = 8.dp), style = type.titleSmall)
        Toggle("See tasks", checked = can.view) { can = if (it) can.copy(view = true, done = true) else can.copy(view = false, change = false, complete = false, clear = false) }
        Toggle("See checked off tasks", checked = can.done && can.view) { can = if (it) can.copy(view = true, done = true) else can.copy(done = false, clear = false) }
        Toggle("Add tasks", checked = can.add) { can = can.copy(add = it) }
        Toggle("Check off tasks", checked = can.complete) { can = can.copy(complete = it, view = can.view || it) }
        Toggle("Change tasks", checked = can.change) { can = can.copy(change = it, view = can.view || it) }
        Toggle("Delete checked off tasks", checked = can.clear) { can = can.copy(clear = it, view = can.view || it, done = can.done || it) }
        Field(name, { name = it }, label = "Name", hint = preset?.name ?: "Guest link", max = 100)
        Small(if (can.view) "Only you see this." else "Shown to people who open the link, instead of the name of the project.")
        val periods = listOf(DAY_MS to "In 1 day", 7 * DAY_MS to "In 7 days", 30 * DAY_MS to "In 30 days", 365 * DAY_MS to "In a year", 0L to "Never")
        Select("Expires", if (link?.expiresAt != null) periods + (-1L to formatMoment(link.expiresAt)) else periods, period) { period = it }
        Toggle("Ask for a password", checked = protect) { protect = it }
        // Shown, as it's meant to be told to others.
        if (protect) Field(password, { password = it }, label = "Password of the link", hint = if (link?.hasPassword == true) "Unchanged" else "Something easy to tell", max = 256, sentences = false)
        val ready = (can.view || can.add) && (!protect || password.length >= 4 || (password.isEmpty() && link?.hasPassword == true))
        Button(if (link != null) "Save" else "Create guest link", Modifier.fillMaxWidth().padding(top = 6.dp), Weight.Primary, enabled = ready, busy = busy) {
            // A second tap can come before the button knows.
            if (busy) return@Button
            var input = (json.encodeToJsonElement(Can.serializer(), can) as JsonObject) + jsonOf("name" to name.trim().ifEmpty { preset?.name ?: "Guest link" })
            if (period >= 0) input += jsonOf("expires_at" to if (period > 0) System.currentTimeMillis() + period else null)
            if (!protect) input += jsonOf("password" to null) else if (password.isNotEmpty()) input += jsonOf("password" to password)
            busy = true
            launch {
                val saved = if (link != null) space.request("PATCH", "/links/${link.id}", input) else space.request("POST", "/projects/${project.id}/links", input)
                busy = false
                if (saved != null) {
                    close()
                    done()
                }
            }
        }
    }
}

// Templates.

/** Shown on a project that is only there to change a template. */
@Composable
fun TemplateBanner(project: Project) {
    val ui = ui
    val state = state
    val origin = ui.origins[project.id]?.takeIf { it.editing } ?: return
    val template = state.data.templates.find { it.id == origin.template }
    if (template == null) return Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp).fillMaxWidth().clip(shapes.large).background(tones.accentSoft).padding(14.dp), Arrangement.spacedBy(9.dp)) {
        Text("The template that you were editing is gone.", style = type.titleSmall)
        Text("You can go on with this as a project.")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button("Keep the project", kind = Weight.Primary) {
                ui.origins[project.id] = null
                if (project.editing != null) ui.actions.update(project, jsonOf("editing" to null))
            }
            Button("Delete it", kind = Weight.Quiet) {
                ui.actions.deleteWithUndo(project)
                ui.leave("/project/${project.id}")
            }
        }
    }
    fun done() {
        ui.actions.delete(project)
        ui.origins[project.id] = null
        ui.leave("/project/${project.id}")
    }
    /** Returns the template, or nothing when it can't be saved. Then the project stays. */
    fun save(): Template? {
        val tasks = state.data.tasks.filter { it.projectId == project.id && !it.isDone }
        val next = snapshot(project, state.data.sectionsOf(project.id), tasks, origin.day, origin.given).copy(kind = template.data.kind)
        if (next != template.data && !ui.actions.saveTemplate(template.name, next, template.id)) return null
        done()
        return template.copy(data = next)
    }
    Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp).fillMaxWidth().clip(shapes.large).background(tones.accentSoft).padding(14.dp), Arrangement.spacedBy(9.dp)) {
        Text("You’re editing the template “${template.name}”.", style = type.titleSmall)
        Text("Change this project as you like, then save it.${if (template.data.hasDates) " Dates count from ${format(origin.day, "EEEEdMMMM")}." else ""}")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button("Save", kind = Weight.Primary) { save() }
            Button("Use") { save()?.let { ui.useTemplate(it) } }
            Button("Cancel", kind = Weight.Quiet) { ui.ask("Stop editing ${quoted(template.name)}?", "Your changes to the template will be lost.", "Stop editing") { done() } }
        }
    }
}

/** When this project is also here as one of someone else, to merge them. */
@Composable
fun DoubleBanner(project: Project) {
    val ui = ui
    val double = state.data.doubles.find { it.projectId == project.id || it.otherId == project.id } ?: return
    var busy by remember { mutableStateOf(false) }
    val input = jsonOf("project_id" to double.projectId, "into" to double.otherId)
    fun send(method: String, body: JsonObject, then: (JsonElement) -> Unit = {}) {
        if (busy) return
        busy = true
        ui.launch {
            try {
                ui.space.request(method, "/me/doubles", body)?.let(then)
            } finally {
                busy = false
            }
        }
    }
    Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp).fillMaxWidth().clip(shapes.large).background(tones.accentSoft).padding(14.dp), Arrangement.spacedBy(9.dp)) {
        Text("You have this project twice", style = type.titleSmall)
        Text("One is yours and one is of ${double.owner}. Merge them to work in the same project together.")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button("Merge…", kind = Weight.Primary) {
                send("POST", input + jsonOf("preview" to true)) { answer ->
                    val merged = json.decodeFromJsonElement(Merged.serializer(), answer)
                    ui.ask("Merge ${quoted(double.name)} into the one of ${double.owner}?", describeMerge(merged, double.owner), "Merge projects", danger = false) {
                        send("POST", input) {
                            ui.leave("/project/${project.id}")
                            ui.openProject(double.otherId)
                            ui.tell("Merged. You and ${double.owner} now use the same project")
                        }
                    }
                }
            }
            Button("Keep both", kind = Weight.Quiet) {
                ui.ask("Keep both projects?", "Each stays as it is, and Wobbo doesn’t ask this again.", "Keep both", danger = false) { send("DELETE", input) }
            }
        }
    }
}

private val taskList = ListSerializer(Task.serializer())

/** Save a project, or a task with its subtasks, as a template. */
fun Ui.saveTemplate(project: Project? = null, task: Task? = null) = sheet("Save as template", project = { project?.id ?: task?.projectId }) { close ->
    val state = state
    val within = project ?: state.project(task!!.projectId) ?: return@sheet close()
    val origin = remember { if (task == null) origins[within.id] else null }
    val original = remember { state.data.templates.find { it.id == origin?.template } }
    var replaces by remember { mutableStateOf(original?.id) }
    var name by remember { mutableStateOf(original?.name ?: (task?.name ?: within.name).take(120)) }
    var tasks by remember { mutableStateOf(if (task != null) listOf(task) + state.descendantsOf(task.id) else state.data.tasks.filter { it.projectId == within.id }) }
    var include by remember { mutableStateOf<Boolean?>(null) }
    var picked by remember { mutableStateOf(origin?.day) }
    // We only have open tasks at hand. Without a connection it's just those.
    if (task == null) LaunchedEffect(Unit) { runCatching { space.api.get("/templates/source/${within.id}", taskList) }.onSuccess { tasks = it } }
    fun isOpen(each: Task) = !each.isDone || each.id == task?.id
    val completed = tasks.count { !isOpen(it) }
    // Such as a packing list where everything was checked off.
    val withCompleted = include ?: (completed == tasks.size && completed > 0)
    val chosen = tasks.filter { (withCompleted || isOpen(it)) && (task != null || !state.isPutAway(it)) }
    val day = picked ?: suggestDay(chosen, task != null)
    val data = snapshot(within, if (task != null) emptyList() else state.data.sectionsOf(within.id), chosen, day ?: state.today).let {
        if (task != null) it.copy(kind = "task") else it.copy(kind = original?.data?.kind ?: "project")
    }
    Column(formPadding, Arrangement.spacedBy(12.dp)) {
        Text("Keeps a copy to use again later. ${describe(data)}.", color = tones.muted)
        if (state.data.templates.isNotEmpty()) Select("Save as", listOf<Pair<String?, String>>(null to "A new template") + state.data.templates.map { it.id to "Replace ${it.name}" }, replaces) { id ->
            replaces = id
            state.data.templates.find { it.id == id }?.let { name = it.name }
        }
        Field(name, { name = it }, label = "Name", max = 120)
        if (completed > 0) Toggle(if (completed == 1) "Include a completed task" else "Include $completed completed tasks", checked = withCompleted) { include = it }
        if (day != null) {
            DateRow("Dates count from", day) { picked = it }
            Small("Such as the day you leave. You pick that day again when using the template.")
            val dated = chosen.filter { it.dueDate != null }.sortedWith(compareBy<Task> { it.dueDate }.then(byPosition))
            for (each in dated.take(6)) Row(horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                Text(each.name, Modifier.weight(1f), style = type.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Small(describeDays(daysBetween(day, each.dueDate!!)))
            }
            if (dated.size > 6) Small("and ${dated.size - 6} more, up to ${formatDate(dated.last().dueDate!!, state.today)}")
        }
        Button(if (replaces != null) "Update template" else "Save template", Modifier.fillMaxWidth(), Weight.Primary, enabled = name.isNotBlank()) {
            if (actions.saveTemplate(name.trim(), data, replaces)) close()
        }
    }
}

/** A date to choose in a calendar. */
@Composable
fun DateRow(title: String, value: String, onPick: (String) -> Unit) {
    val ui = ui
    Row(Modifier.fillMaxWidth().clip(shapes.small).clickable(role = Role.Button) { ui.sheet(title) { close -> Days(value, Modifier.padding(sheetPadding).padding(bottom = 12.dp)) { close(); onPick(it) } } }.heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), style = type.bodyLarge)
        Text(format(value, "EEEdMMM"), color = tones.accent, style = type.labelMedium)
    }
}

/** Pick a template, and add what is in it. */
fun Ui.useTemplate(template: Template? = null, into: String? = null) {
    if (template != null) return applyTemplate(template, into)
    sheet("Use a template", full = true) { close ->
        val state = state
        var search by remember { mutableStateOf("") }
        val words = wordsOf(search)
        // Also by what is in it.
        fun found(list: List<Template>) = list.filter { each -> fold("${each.name} ${each.data.tasks.joinToString(" ") { it.content }}").let { text -> words.all { it in text } } }
        val own = found(state.data.templates)
        val examples = found(EXAMPLES)
        fun choose(choice: Template) {
            close()
            applyTemplate(choice, into)
        }
        Field(search, { search = it }, Modifier.padding(sheetPadding).padding(bottom = 6.dp), hint = "Find a template", icon = Symbol.Search) { (own + examples).firstOrNull()?.let(::choose) }
        if (state.data.templates.isEmpty() && search.isEmpty()) Text("Save a project as a template from its menu, and it shows up here.", Modifier.padding(20.dp, 6.dp), tones.muted)
        for (each in own) TemplateItem(each) { choose(each) }
        if (examples.isNotEmpty()) Small("Examples", Modifier.padding(20.dp, 10.dp, 20.dp, 2.dp))
        for (each in examples) TemplateItem(each) { choose(each) }
        if (own.isEmpty() && examples.isEmpty()) Text("Nothing found", Modifier.padding(20.dp), tones.muted)
        if (state.data.templates.isNotEmpty()) TextLink("Edit and manage templates", Modifier.padding(horizontal = 14.dp, vertical = 8.dp)) { close(); open("/settings/templates") }
    }
}

@Composable
fun TemplateItem(template: Template, onClick: () -> Unit) = Item(template.name, about = describe(template.data), lead = { Box(Modifier.width(20.dp), Alignment.Center) { Dot(colorNamed(template.data.color)) } }, onClick = onClick)

private fun Ui.applyTemplate(template: Template, into: String?) = sheet(template.name, full = true, project = { into }) { close ->
    val state = state
    val today = state.today
    val data = template.data
    // A single task usually goes where the user is.
    var to by remember { mutableStateOf(into ?: if (data.kind == "project") null else page.removePrefix("/project/").takeIf { id -> state.activeProjects.any { it.id == id } } ?: state.activeProjects.firstOrNull()?.id) }
    var name by remember { mutableStateOf(template.name) }
    var day by remember { mutableStateOf(firstDay(data, today)) }
    val early = data.tasks.count { (dateOf(it, day) ?: today) < today }
    Column(formPadding, Arrangement.spacedBy(10.dp)) {
        Select("Add to", listOf<Pair<String?, String>>(null to "A new project") + state.activeProjects.map { it.id to it.name }, to) { to = it }
        if (to == null) Field(name, { name = it }, label = "Name", max = 120)
        if (data.hasDates) {
            Text("When is it?", style = type.titleSmall)
            Days(day) { day = it }
            Small("The dates below are counted from this day.")
            if (early > 0) Small("${if (early == 1) "One task is" else "$early tasks are"} due before today with this day.", color = tones.danger)
        }
        Column(Modifier.fillMaxWidth().clip(shapes.large).background(tones.row).padding(14.dp), Arrangement.spacedBy(6.dp)) {
            fun level(task: TemplateTask): Int = task.parent?.let { 1 + level(data.tasks[it]) } ?: 0
            fun section(task: TemplateTask): Int = task.parent?.let { section(data.tasks[it]) } ?: task.section ?: -1
            for ((i, title) in (listOf("") + data.sections).withIndex()) {
                val tasks = data.tasks.filter { section(it) == i - 1 }
                if (title.isNotEmpty()) Text(title, Modifier.padding(top = 4.dp), style = type.titleSmall)
                for (task in tasks) Row(Modifier.padding(start = (level(task) * 16).dp), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
                    Box(Modifier.size(13.dp).border(1.4.dp, tones.priority(task.priority), androidx.compose.foundation.shape.CircleShape))
                    Text(plainOf(task.content), Modifier.weight(1f), style = type.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    dateOf(task, day)?.let { date -> Small("${formatDate(date, today)}${task.dueTime?.let { " ${formatTime(it)}" }.orEmpty()}", color = if (date < today) tones.danger else tones.muted) }
                }
            }
        }
        Button(if (to == null) "Create project" else if (data.tasks.size == 1) "Add task" else "Add ${data.tasks.size} tasks", Modifier.fillMaxWidth(), Weight.Primary, enabled = to != null || name.isNotBlank()) {
            close()
            val (id, inputs) = actions.useTemplate(data, day, if (to == null) name.trim() else null, to)
            if (to == null && template.id.isNotEmpty()) origins[id] = Origins.Origin(template.id, day)
            openProject(id)
            markFresh(inputs.mapNotNull { it["id"].text })
        }
        if (template.id.isNotEmpty()) Button("Edit template", Modifier.fillMaxWidth(), Weight.Quiet) { close(); editTemplate(template, day) }
    }
}

/** Make a project of a template, to change it and save it again. */
fun Ui.editTemplate(template: Template, day: String = firstDay(template.data, current.today)) {
    // Go on with it when that was started before.
    origins.editing(template.id)?.let { return openProject(it) }
    val (id, inputs) = actions.useTemplate(template.data, day, "${template.name} (template)".take(120), quiet = true, editing = template.id)
    val given = givenTo(template.data, inputs)
    origins[id] = Origins.Origin(template.id, day, true, given)
    openProject(id)
}
