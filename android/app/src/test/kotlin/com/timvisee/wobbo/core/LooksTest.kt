package com.timvisee.wobbo.core

import org.junit.Assert.assertEquals
import org.junit.Test

class LooksTest {
    @Test
    fun `keeps what someone else changed in a look meanwhile`() {
        val before = Look(tint = "pink", header = "hills", position = 0)
        val now = before.copy(header = "city", emoji = "🎉")
        assertEquals(now, mergeLook(before, before, now))
        assertEquals(now.copy(tint = "blue"), mergeLook(before, before.copy(tint = "blue"), now))
        val picture = before.copy(header = "image", image = "x", position = 20)
        assertEquals(picture.copy(emoji = "🎉"), mergeLook(before, picture, now))
        assertEquals(Look(emoji = "🎉"), mergeLook(null, null, Look(emoji = "🎉")))
        assertEquals(null, mergeLook(before, null, before))
    }
}
