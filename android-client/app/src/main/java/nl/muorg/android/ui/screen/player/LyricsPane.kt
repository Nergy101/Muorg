package nl.muorg.android.ui.screen.player

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import nl.muorg.android.data.api.schema.TrackLyrics
import nl.muorg.android.data.repository.LyricsSource
import nl.muorg.android.ui.icon.LucideIcon
import nl.muorg.android.ui.theme.MuorgShapes

/** One timestamped line from an LRC lyrics document. */
data class LrcLine(
    val timeSeconds: Double,
    val text: String,
)

private val LRC_LINE = Regex("""^\[(\d{1,2}):(\d{1,2})(?:\.(\d{1,3}))?\](.*)$""")

/**
 * Parse timestamped lines out of an LRC document, in time order.
 *
 * Lines without a timestamp — the `[ar:]` / `[ti:]` metadata headers, blank
 * separators — are dropped, as are timestamps with no text after them.
 */
fun parseLrc(text: String): List<LrcLine> = text.split(Regex("\\r?\\n")).mapNotNull { raw ->
    val match = LRC_LINE.matchEntire(raw.trim()) ?: return@mapNotNull null
    val minutes = match.groupValues[1].toInt()
    val seconds = match.groupValues[2].toInt()
    val fraction = match.groupValues[3].let { value ->
        if (value.isEmpty()) 0.0
        else value.padEnd(3, '0').take(3).toInt() / 1000.0
    }
    val lineText = match.groupValues[4].trim()
    if (lineText.isEmpty()) null
    else LrcLine(minutes * 60 + seconds + fraction, lineText)
}.sortedBy { it.timeSeconds }

/** Index of the line playing at [positionSeconds], or -1 before the first line. */
fun activeLrcIndex(lines: List<LrcLine>, positionSeconds: Double): Int {
    var index = -1
    for (i in lines.indices) {
        if (lines[i].timeSeconds <= positionSeconds) index = i else break
    }
    return index
}

/**
 * The lyrics slot used in place of the player's album art.
 *
 * Plain lyrics stay as a scrollable block. LRC lyrics follow the playhead and
 * scroll to the active line, matching the desktop and web players.
 */
@Composable
fun LyricsPane(
    lyrics: TrackLyrics,
    positionMs: Long,
    source: LyricsSource? = null,
    modifier: Modifier = Modifier,
) {
    val lines = remember(lyrics.lyrics, lyrics.syncFormat) {
        if (lyrics.syncFormat == "lrc") parseLrc(lyrics.lyrics) else emptyList()
    }
    val synced = lyrics.syncFormat == "lrc" && lines.isNotEmpty()
    val activeIndex = if (synced) activeLrcIndex(lines, positionMs / 1000.0) else -1
    val listState = rememberLazyListState()
    val context = LocalContext.current

    LaunchedEffect(activeIndex) {
        if (activeIndex >= 0) listState.animateScrollToItem(activeIndex)
    }

    LazyColumn(
        modifier = modifier,
        state = listState,
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = if (synced) Arrangement.Top else Arrangement.Center,
        contentPadding = PaddingValues(vertical = 16.dp),
    ) {
        if (source != null && source != LyricsSource.EMBEDDED) {
            item {
                val label = "via ${source.label}" +
                    if (source == LyricsSource.LASTWAVE) " · clashgram.org" else ""
                val sourceModifier = Modifier.fillMaxWidth().padding(bottom = 8.dp).then(
                    if (source == LyricsSource.LASTWAVE) {
                        Modifier.clickable {
                            runCatching {
                                context.startActivity(
                                    Intent(Intent.ACTION_VIEW, Uri.parse("https://clashgram.org/")),
                                )
                            }
                        }
                    } else {
                        Modifier
                    },
                )
                Text(
                    text = label,
                    modifier = sourceModifier,
                    textAlign = TextAlign.Center,
                    style = MaterialTheme.typography.labelSmall,
                    color = Color.White.copy(alpha = 0.45f),
                )
            }
        }
        if (synced) {
            itemsIndexed(lines, key = { index, _ -> index }) { index, line ->
                val active = index == activeIndex
                Text(
                    text = line.text,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 6.dp),
                    textAlign = TextAlign.Center,
                    style = if (active) MaterialTheme.typography.titleMedium
                    else MaterialTheme.typography.bodyMedium,
                    color = if (active) Color.White else Color.White.copy(alpha = 0.45f),
                )
            }
        } else {
            item {
                Text(
                    text = lyrics.lyrics,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp, vertical = 8.dp),
                    textAlign = TextAlign.Center,
                    style = MaterialTheme.typography.bodyMedium,
                    color = Color.White.copy(alpha = 0.80f),
                )
            }
        }
    }
}

/** The small pill below the artwork: Lyrics / Album art. */
@Composable
fun LyricsToggleButton(
    showLyrics: Boolean,
    accent: Color,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val contentColor = if (showLyrics) accent else Color.White.copy(alpha = 0.80f)
    val description = if (showLyrics) "Show album art" else "Show lyrics"
    TextButton(
        onClick = onClick,
        modifier = modifier
            .border(
                width = 1.dp,
                color = if (showLyrics) accent.copy(alpha = 0.65f)
                else Color.White.copy(alpha = 0.15f),
                shape = MuorgShapes.pill,
            )
            .semantics { contentDescription = description },
        colors = ButtonDefaults.textButtonColors(contentColor = contentColor),
        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
    ) {
        LucideIcon(
            name = "file-text",
            tint = contentColor,
            modifier = Modifier.size(14.dp),
        )
        Spacer(modifier = Modifier.width(4.dp))
        Text(
            text = if (showLyrics) "Album art" else "Lyrics",
            style = MaterialTheme.typography.labelSmall,
        )
    }
}
