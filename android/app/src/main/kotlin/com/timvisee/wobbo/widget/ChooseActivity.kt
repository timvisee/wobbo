package com.timvisee.wobbo.widget

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.timvisee.wobbo.app
import com.timvisee.wobbo.core.Appearance
import com.timvisee.wobbo.data.Space
import com.timvisee.wobbo.ui.*
import kotlinx.coroutines.launch

/** Which list a widget shows, asked when adding it. */
class ChooseActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val id = intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID)
        val result = Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
        // Going back doesn't add it.
        setResult(Activity.RESULT_CANCELED, result)
        if (id == AppWidgetManager.INVALID_APPWIDGET_ID) return finish()
        Device.load(this)
        setContent {
            val spaces by produceState<List<Space>?>(null) {
                app.accounts.start()
                value = app.accounts.all.value.orEmpty().filter { it.session != null }.mapNotNull { app.accounts.space(it.id) }.filter { !it.isEmpty }
            }
            val current = app.accounts.current.collectAsState().value
            val first = current?.state?.collectAsState()?.value
            WobboTheme(first?.settings?.look ?: Appearance(), isDark(Device.theme), first?.accent ?: "green", Device.colors) {
                Choices(spaces ?: return@WobboTheme, current, Widgets.choiceOf(this, id)) { choice ->
                    Widgets.choose(this, id, choice)
                    app.scope.launch { Widgets.update(applicationContext) }
                    setResult(Activity.RESULT_OK, result)
                    finish()
                }
            }
        }
    }
}

@Composable
private fun Choices(spaces: List<Space>, current: Space?, /** When it's changed later on. */ before: Choice?, onChoose: (Choice) -> Unit) = LazyColumn(
    Modifier.fillMaxSize().background(tones.background), contentPadding = WindowInsets.safeDrawing.add(WindowInsets(0.dp, 16.dp, 0.dp, 16.dp)).asPaddingValues(),
) {
    item { Text(if (spaces.isEmpty()) "Open Wobbo to sign in first" else "Choose a list", Modifier.padding(horizontal = 20.dp, vertical = 10.dp), tones.text, style = type.headlineMedium) }
    for (space in spaces.sortedByDescending { it.id == current?.id }) item(space.id) {
        val state by space.state.collectAsState()
        fun choose(page: String) = onChoose(Choice(space.id, page))
        fun isChosen(page: String) = before == Choice(space.id, page)
        CompositionLocalProvider(LocalState provides state) {
            Column {
                // There can be more than one.
                if (spaces.size > 1) Small("${space.account.name}, ${space.account.server.substringAfter("://")}", Modifier.padding(start = 20.dp, top = 18.dp, bottom = 4.dp))
                Item("Today", Symbol.Today, chosen = isChosen("/today")) { choose("/today") }
                Item("Upcoming", Symbol.Calendar, chosen = isChosen("/upcoming")) { choose("/upcoming") }
                if (state.data.projects.any { state.isShared(it.id) }) Item("Assigned to me", Symbol.User, chosen = isChosen("/assigned")) { choose("/assigned") }
                for (project in state.activeProjects) (if (project.isInbox) "/inbox" else "/project/${project.id}").let { page -> Item(project.name, chosen = isChosen(page), lead = { ProjectMark(project) }) { choose(page) } }
                for (name in state.labels) Item(name, Symbol.Label, chosen = isChosen(labelPath(name)), color = labelColor(name)) { choose(labelPath(name)) }
            }
        }
    }
}
