package nl.muorg.android.ui.screen.wrapped

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import nl.muorg.android.data.api.schema.WrappedEntityStat
import nl.muorg.android.data.api.schema.WrappedReport
import nl.muorg.android.ui.component.LocalBottomInset
import nl.muorg.android.ui.component.OrcLoading
import nl.muorg.android.ui.icon.mageIconRes
import nl.muorg.android.ui.theme.MuorgShapes
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

private const val MIN_YEAR = 1970

private fun formatDuration(secs: Long): String {
    val h = secs / 3600
    val m = (secs % 3600) / 60
    return when {
        h >= 24 -> "${h / 24}d ${h % 24}h"
        h > 0 -> "${h}h ${m}m"
        else -> "${m}m"
    }
}

private fun formatDate(unixSecs: Long?): String {
    if (unixSecs == null) return "—"
    return SimpleDateFormat("EEE, MMM d", Locale.getDefault()).format(Date(unixSecs * 1000))
}

private val WEEKDAY_LABELS = listOf("Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat")
private val MONTH_LABELS = listOf("Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec")

private fun monthOf(unixSecs: Long): Int =
    Calendar.getInstance().apply { timeInMillis = unixSecs * 1000 }.get(Calendar.MONTH)

/**
 * Bar labels for a day/week strip: full dates when there are few bars,
 * otherwise the month name on the first bar of each month (the x-axis).
 */
private fun axisLabels(unixSecs: List<Long>, secs: List<Long>): List<Pair<String, Long>> {
    if (unixSecs.size <= 24) return unixSecs.zip(secs).map { (u, s) -> formatDate(u) to s }
    var prev = -1
    return unixSecs.mapIndexed { i, u ->
        val m = monthOf(u)
        val label = if (m != prev) {
            prev = m
            MONTH_LABELS[m]
        } else ""
        label to secs[i]
    }
}

@Composable
private fun SectionTitle(text: String) {
    Text(
        text = text.uppercase(),
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
    )
}

@Composable
private fun StatCard(label: String, value: String, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.4f), MuorgShapes.card)
            .padding(horizontal = 10.dp, vertical = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = value,
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.onSurface,
        )
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun RankedRow(index: Int, label: String, value: String) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = "${index + 1}",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(20.dp),
        )
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.weight(1f),
            maxLines = 1,
        )
        Text(
            text = value,
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun EntityList(entries: List<WrappedEntityStat>, limit: Int, value: (WrappedEntityStat) -> String) {
    entries.take(limit).forEachIndexed { i, e ->
        RankedRow(index = i, label = e.key, value = value(e))
    }
}

/** Horizontal bar chart; [secs] picks the value each bar is scaled against. */
@Composable
private fun BarChart(
    rows: List<Pair<String, Long>>,
    height: androidx.compose.ui.unit.Dp = 96.dp,
) {
    val max = rows.maxOfOrNull { it.second }?.takeIf { it > 0 } ?: 1L
    LazyRow(
        modifier = Modifier.fillMaxWidth().height(height + 16.dp).padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        // Keyed by index: axis labels repeat (most bars are ""), so the label
        // itself cannot be the key.
        itemsIndexed(rows) { _, (label, secs) ->
            Column(
                modifier = Modifier.height(height + 16.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Bottom,
            ) {
                Box(
                    modifier = Modifier
                        .width(if (rows.size > 40) 8.dp else 14.dp)
                        .height(height)
                        .padding(bottom = 2.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .align(Alignment.BottomCenter)
                            .fillMaxWidth()
                            .height(height * (secs.toFloat() / max).coerceIn(0.04f, 1f))
                            .clip(MuorgShapes.pill)
                            .background(MaterialTheme.colorScheme.primary.copy(alpha = 0.7f)),
                    )
                }
                if (rows.size <= 24 || label.isNotBlank()) {
                    Text(
                        text = label,
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                    )
                }
            }
        }
    }
}

/**
 * Year-end "Wrapped" reel, matching the web client's Wrapped view.
 *
 * Reached from Settings → Wrapped. Data comes from the [WrappedViewModel]:
 * the server report with this device's unsynced events merged in, or a
 * local-only report when no server is reachable.
 */
@Composable
fun WrappedScreen(
    onBack: () -> Unit,
    viewModel: WrappedViewModel = hiltViewModel(),
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val report = state.data?.report
    val isLocal = state.data?.source == "local"
    val maxYear = java.util.Calendar.getInstance().get(java.util.Calendar.YEAR) + 1

    val sourceLine = when {
        state.data == null -> "Your year in music"
        isLocal -> "Local-only — no server reachable, built from this device's log"
        state.data!!.pendingCount > 0 ->
            "Includes ${state.data!!.pendingCount} unsynced event${if (state.data!!.pendingCount == 1) "" else "s"} from this device"
        else -> "Server report"
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .background(MaterialTheme.colorScheme.background),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(start = 4.dp, end = 8.dp, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onBack, modifier = Modifier.size(40.dp)) {
                Icon(
                    painter = painterResource(mageIconRes("chevron-left")),
                    contentDescription = "Back",
                    tint = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.size(22.dp),
                )
            }
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = "Wrapped ${state.year}",
                    style = MaterialTheme.typography.titleLarge,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                Text(
                    text = sourceLine,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                )
            }
            IconButton(
                onClick = { viewModel.goYear(-1) },
                enabled = state.year > MIN_YEAR,
                modifier = Modifier.size(40.dp),
            ) {
                Icon(
                    painter = painterResource(mageIconRes("chevron-left")),
                    contentDescription = "Previous year",
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(20.dp),
                )
            }
            IconButton(
                onClick = { viewModel.goYear(1) },
                enabled = state.year < maxYear,
                modifier = Modifier.size(40.dp),
            ) {
                Icon(
                    painter = painterResource(mageIconRes("chevron-right")),
                    contentDescription = "Next year",
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(20.dp),
                )
            }
            IconButton(onClick = { viewModel.refresh() }, modifier = Modifier.size(48.dp)) {
                Icon(
                    painter = painterResource(mageIconRes("refresh")),
                    contentDescription = "Refresh wrapped",
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(20.dp),
                )
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outline.copy(alpha = 0.2f))

        when {
            state.isLoading && report == null -> {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    OrcLoading()
                }
            }

            state.error != null && report == null -> {
                Box(Modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
                    Text(
                        text = state.error ?: "",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }

            report != null -> LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(bottom = LocalBottomInset.current + 8.dp),
            ) {
                if (isLocal) {
                    item(key = "local-banner") {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 16.dp, vertical = 8.dp)
                                .background(
                                    MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.4f),
                                    MuorgShapes.card,
                                )
                                .padding(horizontal = 12.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                painter = painterResource(mageIconRes("wifi")),
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.size(18.dp),
                            )
                            Spacer(Modifier.width(8.dp))
                            Text(
                                text = "Local-only report from this device's log — top lists and discoveries need a server connection.",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }

                item(key = "totals") {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        StatCard("Plays", report.totals.plays.toString(), Modifier.weight(1f))
                        StatCard("Listened", formatDuration(report.totals.listeningSecs), Modifier.weight(1f))
                        StatCard("Tracks", report.totals.distinctTracks.toString(), Modifier.weight(1f))
                        StatCard("Artists", report.totals.distinctArtists.toString(), Modifier.weight(1f))
                    }
                }

                if (report.topTracks.isNotEmpty()) {
                    item(key = "top-tracks-title") { SectionTitle("Top tracks") }
                    itemsIndexed(report.topTracks.take(10), key = { _, t -> "tt-${t.trackId}" }) { i, t ->
                        Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(
                                    text = "${i + 1}",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.width(20.dp),
                                )
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = t.title ?: "Track #${t.trackId}",
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = MaterialTheme.colorScheme.onSurface,
                                        maxLines = 1,
                                    )
                                    Text(
                                        text = t.artist ?: "Unknown artist",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        maxLines = 1,
                                    )
                                }
                                Text(
                                    text = formatDuration(t.seconds),
                                    style = MaterialTheme.typography.labelLarge,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }

                if (report.topArtists.isNotEmpty()) {
                    item(key = "top-artists-title") { SectionTitle("Top artists") }
                    item(key = "top-artists") {
                        EntityList(report.topArtists, 5) { formatDuration(it.seconds) }
                    }
                }
                if (report.topAlbums.isNotEmpty()) {
                    item(key = "top-albums-title") { SectionTitle("Top albums") }
                    item(key = "top-albums") {
                        EntityList(report.topAlbums, 5) { formatDuration(it.seconds) }
                    }
                }
                if (report.topGenres.isNotEmpty()) {
                    item(key = "top-genres-title") { SectionTitle("Top genres") }
                    item(key = "top-genres") {
                        EntityList(report.topGenres, 5) { "${it.plays} plays" }
                    }
                }
                if (report.topYears.isNotEmpty()) {
                    item(key = "top-years-title") { SectionTitle("Top release years") }
                    item(key = "top-years") {
                        EntityList(report.topYears, 5) { formatDuration(it.seconds) }
                    }
                }

                if (report.devices.isNotEmpty()) {
                    item(key = "devices-title") { SectionTitle("Devices") }
                    items(report.devices, key = { "dev-${it.key}" }) { d ->
                        Row(
                            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                painter = painterResource(mageIconRes("screencast")),
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.size(14.dp),
                            )
                            Spacer(Modifier.width(8.dp))
                            Text(
                                text = d.key,
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurface,
                                modifier = Modifier.weight(1f),
                                maxLines = 1,
                            )
                            Text(
                                text = formatDuration(d.seconds),
                                style = MaterialTheme.typography.labelLarge,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }

                if (report.discoveries.trackCount > 0) {
                    item(key = "discoveries-title") { SectionTitle("First discoveries") }
                    item(key = "discoveries") {
                        Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp)) {
                            Text(
                                text = "${report.discoveries.trackCount} new tracks",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Spacer(Modifier.height(6.dp))
                            LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                items(report.discoveries.artists.take(8), key = { "disc-$it" }) { a ->
                                    Text(
                                        text = a,
                                        style = MaterialTheme.typography.labelMedium,
                                        color = MaterialTheme.colorScheme.onSurface,
                                        modifier = Modifier
                                            .background(
                                                MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.4f),
                                                MuorgShapes.pill,
                                            )
                                            .padding(horizontal = 8.dp, vertical = 4.dp),
                                    )
                                }
                            }
                        }
                    }
                }

                if (report.streak.longestRunDays > 0) {
                    item(key = "streak-title") { SectionTitle("Streak") }
                    item(key = "streak") {
                        Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp)) {
                            Text(
                                text = "${report.streak.longestRunDays} days",
                                style = MaterialTheme.typography.titleMedium,
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                            Text(
                                text = "Best day: ${formatDate(report.streak.bestDayUnix)} (${formatDuration(report.streak.bestDaySecs)})",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }

                if (report.daily.isNotEmpty()) {
                    item(key = "daily-title") { SectionTitle("Daily listening") }
                    item(key = "daily") {
                        BarChart(axisLabels(report.daily.map { it.dayUnix }, report.daily.map { it.listeningSecs }))
                    }
                }
                if (report.weekly.isNotEmpty()) {
                    item(key = "weekly-title") { SectionTitle("Weekly listening") }
                    item(key = "weekly") {
                        BarChart(axisLabels(report.weekly.map { it.weekUnix }, report.weekly.map { it.listeningSecs }))
                    }
                }

                if (report.daily.isNotEmpty()) {
                    item(key = "monthly-title") { SectionTitle("Listening by month") }
                    item(key = "monthly") {
                        val secs = LongArray(12)
                        for (d in report.daily) secs[monthOf(d.dayUnix)] += d.listeningSecs
                        BarChart(MONTH_LABELS.mapIndexed { i, lbl -> lbl to secs[i] })
                    }
                }

                if (report.heatmap.isNotEmpty()) {
                    item(key = "heat-title") { SectionTitle("When you listen") }
                    item(key = "heat") { Heatmap(report)
                        }
                }

                item(key = "hours-title") { SectionTitle("By hour of day") }
                item(key = "hours") {
                    val byHour = report.hours.associateBy { it.hour }
                    BarChart((0..23).map { h -> "$h" to (byHour[h.toLong()]?.listeningSecs ?: 0L) })
                }

                item(key = "weekdays-title") { SectionTitle("By weekday") }
                item(key = "weekdays") {
                    val byWd = report.weekdays.associateBy { it.weekday }
                    BarChart((0..6).map { d -> WEEKDAY_LABELS[d] to (byWd[d.toLong()]?.listeningSecs ?: 0L) })
                }

                if (report.ratings.events > 0) {
                    item(key = "ratings-title") { SectionTitle("Ratings") }
                    item(key = "ratings") {
                        Row(
                            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                painter = painterResource(mageIconRes("star-fill")),
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(18.dp),
                            )
                            Spacer(Modifier.width(6.dp))
                            Text(
                                text = report.ratings.averageRating?.let { "%.1f".format(it) } ?: "—",
                                style = MaterialTheme.typography.titleMedium,
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                            Spacer(Modifier.width(12.dp))
                            Text(
                                text = "${report.ratings.events} ratings, ${report.ratings.fiveStars} five-star",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }

                if (report.playlistsCreated > 0 || report.songsAddedToPlaylists > 0 || report.tracksAddedToLibrary > 0) {
                    item(key = "activity-title") { SectionTitle("Library activity") }
                    item(key = "activity") {
                        val parts = buildList {
                            if (report.tracksAddedToLibrary > 0) add("${report.tracksAddedToLibrary} added to library")
                            if (report.playlistsCreated > 0) add("${report.playlistsCreated} playlists created")
                            if (report.songsAddedToPlaylists > 0) add("${report.songsAddedToPlaylists} songs added to playlists")
                        }
                        Text(
                            text = parts.joinToString(" · "),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurface,
                            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp),
                        )
                    }
                }
            }
        }
    }
}

/** 7×24 weekday×hour grid; cell alpha scales with listening time. */
@Composable
private fun Heatmap(report: WrappedReport) {
    val max = report.heatmap.maxOfOrNull { it.listeningSecs }?.takeIf { it > 0 } ?: 1L
    val byKey = report.heatmap.associate { (it.weekday to it.hour) to it.listeningSecs }
    Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
        WEEKDAY_LABELS.forEachIndexed { weekday, label ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = label,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.width(28.dp),
                )
                Row(modifier = Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(1.dp)) {
                    for (hour in 0..23) {
                        val secs = byKey[weekday.toLong() to hour.toLong()] ?: 0L
                        val alpha = if (secs > 0) (secs.toFloat() / max).coerceIn(0.08f, 1f) else 0.06f
                        Box(
                            modifier = Modifier
                                .weight(1f)
                                .height(10.dp)
                                .clip(MuorgShapes.pill)
                                .background(MaterialTheme.colorScheme.primary.copy(alpha = alpha)),
                        )
                    }
                }
            }
        }
        Row(modifier = Modifier.fillMaxWidth().padding(start = 28.dp, top = 2.dp)) {
            listOf("0:00", "6:00", "12:00", "18:00", "23:00").forEach { h ->
                Text(
                    text = h,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}
