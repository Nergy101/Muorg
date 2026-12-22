package nl.muorg.android.ui.screen.player

import org.junit.Assert.assertEquals
import org.junit.Test

class LyricsPaneTest {

    @Test
    fun `parses and sorts timestamped lines and drops metadata`() {
        val lines = parseLrc(
            "[ar:Artist]\n" +
                "[00:02.50]Second\n" +
                "[00:01]First\n" +
                "[00:03.000]   \n" +
                "[ti:Title]",
        )

        assertEquals(2, lines.size)
        assertEquals(1.0, lines[0].timeSeconds, 0.0001)
        assertEquals("First", lines[0].text)
        assertEquals(2.5, lines[1].timeSeconds, 0.0001)
        assertEquals("Second", lines[1].text)
    }

    @Test
    fun `fractional timestamps use milliseconds`() {
        val lines = parseLrc("[00:01.5]half\n[00:01.50]fifty\n[00:01.500]five hundred")

        assertEquals(listOf(1.5, 1.5, 1.5), lines.map { it.timeSeconds })
        assertEquals(listOf("half", "fifty", "five hundred"), lines.map { it.text })
    }

    @Test
    fun `active line follows the playhead`() {
        val lines = parseLrc("[00:01]one\n[00:03]three")

        assertEquals(-1, activeLrcIndex(lines, 0.9))
        assertEquals(0, activeLrcIndex(lines, 1.0))
        assertEquals(0, activeLrcIndex(lines, 2.9))
        assertEquals(1, activeLrcIndex(lines, 3.0))
    }

    @Test
    fun `plain lyrics do not produce synced lines`() {
        assertEquals(emptyList<LrcLine>(), parseLrc("First line\nSecond line"))
    }
}
