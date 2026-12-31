package com.timvisee.wobbo.core

import java.time.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SeasonTest {
    private fun season(month: Int, zone: String = "Europe/Amsterdam") = Season.at(LocalDate.of(2026, month, 15), zone)

    @Test fun followsTheMonths() {
        assertEquals(List(3) { Season.Winter }, listOf(12, 1, 2).map { season(it) })
        assertEquals(listOf(Season.Spring, Season.Spring, Season.Summer, Season.Summer, Season.Autumn, Season.Autumn), listOf(3, 5, 6, 8, 9, 11).map { season(it) })
    }

    @Test fun isTheOtherWayAroundInTheSouth() {
        assertEquals(Season.Summer, season(1, "Australia/Sydney"))
        assertEquals(Season.Winter, season(7, "America/Argentina/Buenos_Aires"))
    }

    @Test fun knowsWhenThereAreFireworks() {
        assertTrue(LocalDate.of(2026, 12, 31).isNewYear)
        assertTrue(LocalDate.of(2027, 1, 1).isNewYear)
        assertFalse(LocalDate.of(2027, 1, 2).isNewYear)
    }
}
