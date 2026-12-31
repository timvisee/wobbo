// The season outside, for the landscape. See `web/src/lib/season.ts`.

package com.timvisee.wobbo.core

import java.time.LocalDate
import java.time.Month
import java.time.ZoneId

enum class Season {
    Winter, Spring, Summer, Autumn;

    companion object {
        /** Time zones where it is summer in January. */
        private val SOUTH = Regex("^(Australia|Antarctica)/|Auckland|Johannesburg|Sao_Paulo|Argentina|Buenos_Aires|Santiago|Montevideo|Asuncion|Maputo|Harare")

        fun at(date: LocalDate, zone: String = ZoneId.systemDefault().id) = entries[(date.monthValue + (if (SOUTH.containsMatchIn(zone)) 6 else 0)) % 12 / 3]
    }
}

/** The last day of the year and the first. */
val LocalDate.isNewYear get() = (month == Month.DECEMBER && dayOfMonth == 31) || (month == Month.JANUARY && dayOfMonth == 1)
