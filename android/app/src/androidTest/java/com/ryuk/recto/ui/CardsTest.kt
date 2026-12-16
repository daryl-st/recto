package com.ryuk.recto.ui

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class CardsTest {
    @Test
    fun aPassageSaysWhereItWasCut() {
        assertEquals("It was so.", shortened("It was so."))
        assertEquals("…since. There was no rest for me…", shortened("since. There was no rest for me,"))
        assertEquals("“Come here,” he said.\nShe came.", shortened("  “Come  here,” he said.\n\n  She came. "))
        val long = shortened("Word ".repeat(400))
        assertTrue(long.length < 660 && long.endsWith("…"))
    }
}
