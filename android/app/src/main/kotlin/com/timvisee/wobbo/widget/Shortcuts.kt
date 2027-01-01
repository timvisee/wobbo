package com.timvisee.wobbo.widget

import android.content.Context
import android.content.Intent
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import com.timvisee.wobbo.MainActivity
import com.timvisee.wobbo.R

/** What holding the icon of the app offers. */
object Shortcuts {
    fun publish(context: Context) {
        fun shortcut(id: String, title: Int, icon: Int, page: String, add: Boolean = false) =
            ShortcutInfoCompat.Builder(context, id).setShortLabel(context.getString(title)).setIcon(IconCompat.createWithAdaptiveBitmap(drawn(context, icon)))
                .setIntent(Intent(context, MainActivity::class.java).setAction(MainActivity.OPEN).putExtra("page", page).putExtra("add", add)).build()
        // Some systems limit how often this can be done, and then it's there already.
        runCatching {
            ShortcutManagerCompat.setDynamicShortcuts(context, listOf(
                shortcut("add", R.string.add_task, R.drawable.shortcut_plus, "/today", add = true),
                shortcut("search", R.string.search, R.drawable.shortcut_search, "/search"),
                shortcut("today", R.string.today, R.drawable.shortcut_today, "/today"),
            ))
        }
    }

    private fun drawn(context: Context, icon: Int): android.graphics.Bitmap {
        val drawable = context.getDrawable(icon)!!
        val bitmap = android.graphics.Bitmap.createBitmap(drawable.intrinsicWidth, drawable.intrinsicHeight, android.graphics.Bitmap.Config.ARGB_8888)
        drawable.setBounds(0, 0, bitmap.width, bitmap.height)
        drawable.draw(android.graphics.Canvas(bitmap))
        return bitmap
    }
}
