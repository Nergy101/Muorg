package nl.muorg.android.ui.screen.wrapped

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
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

/** The three reel pages, in order; the last loops back to the first. */
private const val PAGE_COUNT = 3

/** Auto-advance delay per page; manual navigation stops it for the session. */
private const val ADVANCE_MS = 7000L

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

private val cardBackground @Composable get() = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.35f)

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
private fun PageHeadline(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.headlineSmall,
        color = MaterialTheme.colorScheme.onSurface,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
    )
}

/** A rounded card holding one labeled block of content. */
@Composable
private fun InfoCard(
    title: String,
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 4.dp)
            .clip(MuorgShapes.card)
            .background(cardBackground)
            .padding(horizontal = 14.dp, vertical = 10.dp),
    ) {
        Text(
            text = title.uppercase(),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.height(6.dp))
        content()
    }
}

@Composable
private fun StatCard(label: String, value: String, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .clip(MuorgShapes.card)
            .background(cardBackground)
            .padding(horizontal = 10.dp, vertical = 12.dp),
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
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 7.dp),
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

/** Horizontal bar chart inside a card; [height] sets the bar area. */
@Composable
private fun BarChart(
    rows: List<Pair<String, Long>>,
    height: Dp = 110.dp,
) {
    val max = rows.maxOfOrNull { it.second }?.takeIf { it > 0 } ?: 1L
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 4.dp)
            .clip(MuorgShapes.card)
            .background(cardBackground)
            .padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
        LazyRow(
            modifier = Modifier.fillMaxWidth().height(height + 18.dp),
            horizontalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            // Keyed by index: axis labels repeat (most bars are ""), so the
            // label itself cannot be the key.
            itemsIndexed(rows) { _, (label, secs) ->
                Column(
                    modifier = Modifier.height(height + 18.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Bottom,
                ) {
                    Box(
                        modifier = Modifier
                            .width(if (rows.size > 40) 7.dp else 16.dp)
                            .height(height)
                            .padding(bottom = 2.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .align(Alignment.BottomCenter)
                                .fillMaxWidth()
                                .height(height * (secs.toFloat() / max).coerceIn(0.04f, 1f))
                                .clip(MuorgShapes.pill)
                                .background(MaterialTheme.colorScheme.primary.copy(alpha = 0.75f)),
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
}

/**
 * Year-end "Wrapped" reel, matching the web/desktop clients: three pages
 * (overview, top fives, calendar) that auto-advance with a page animation.
 * Tapping a progress segment or swiping manually jumps to that page and
 * stops the auto-advance.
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
    val maxYear = Calendar.getInstance().get(Calendar.YEAR) + 1

    val sourceLine = when {
        state.data == null -> "Your year in music"
        isLocal -> "Local-only — no server reachable, built from this device's log"
        state.data!!.pendingCount > 0 ->
            "Includes ${state.data!!.pendingCount} unsynced event${if (state.data!!.pendingCount == 1) "" else "s"} from this device"
        else -> "Server report"
    }

    val scope = rememberCoroutineScope()
    val pagerState = rememberPagerState(pageCount = { PAGE_COUNT })
    var autoAdvance by remember { mutableStateOf(true) }
    var segmentProgress by remember { mutableFloatStateOf(1f) }

    // A manual swipe pauses the auto-advance.
    LaunchedEffect(pagerState.interactionSource) {
        pagerState.interactionSource.interactions.collect { interaction ->
            if (interaction is DragInteraction.Start) autoAdvance = false
        }
    }

    // Auto-advance with a page animation every ADVANCE_MS; the current
    // segment fills while waiting. Any manual navigation stops this loop.
    LaunchedEffect(pagerState.currentPage, autoAdvance) {
        if (!autoAdvance) {
            segmentProgress = 1f
            return@LaunchedEffect
        }
        segmentProgress = 0f
        val start = withFrameNanos { it }
        while (true) {
            val p = ((withFrameNanos { it } - start) / 1_000_000f / ADVANCE_MS).coerceIn(0f, 1f)
            segmentProgress = p
            if (p >= 1f) break
            delay(32)
        }
        if (autoAdvance) {
            pagerState.animateScrollToPage((pagerState.currentPage + 1) % PAGE_COUNT)
        }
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

        // Progress segments: tap one to jump to that page and stop auto-advance.
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            for (i in 0 until PAGE_COUNT) {
                val fill = when {
                    i < pagerState.currentPage -> 1f
                    i == pagerState.currentPage -> if (autoAdvance) segmentProgress else 1f
                    else -> 0f
                }
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .height(16.dp)
                        .clip(MuorgShapes.pill)
                        .clickable {
                            autoAdvance = false
                            scope.launch { pagerState.animateScrollToPage(i) }
                        },
                ) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.5f), MuorgShapes.pill),
                    )
                    Box(
                        modifier = Modifier
                            .fillMaxHeight()
                            .fillMaxWidth(fill)
                            .background(MaterialTheme.colorScheme.primary, MuorgShapes.pill),
                    )
                }
            }
        }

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

            report != null -> HorizontalPager(
                state = pagerState,
                modifier = Modifier.fillMaxSize(),
            ) { page ->
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(bottom = LocalBottomInset.current + 8.dp),
                ) {
                    when (page) {
                        0 -> overviewPage(report, isLocal)
                        1 -> topPage(report)
                        else -> calendarPage(report)
                    }
                }
            }
        }
    }
}

/** Page 1: headline numbers, monthly chart, streak, ratings, library activity. */
private fun LazyListScope.overviewPage(report: WrappedReport, isLocal: Boolean) {
    if (isLocal) {
        item(key = "local-banner") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 8.dp)
                    .clip(MuorgShapes.card)
                    .background(cardBackground)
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

    item(key = "headline") { PageHeadline("Your year in numbers") }

    item(key = "totals") {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            StatCard("Plays", report.totals.plays.toString(), Modifier.weight(1f))
            StatCard("Listened", formatDuration(report.totals.listeningSecs), Modifier.weight(1f))
            StatCard("Tracks", report.totals.distinctTracks.toString(), Modifier.weight(1f))
            StatCard("Artists", report.totals.distinctArtists.toString(), Modifier.weight(1f))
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

    if (report.streak.longestRunDays > 0) {
        item(key = "streak") {
            InfoCard("Longest streak") {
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

    if (report.ratings.events > 0) {
        item(key = "ratings") {
            InfoCard("Ratings") {
                Row(verticalAlignment = Alignment.CenterVertically) {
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
    }

    if (report.playlistsCreated > 0 || report.songsAddedToPlaylists > 0 || report.tracksAddedToLibrary > 0) {
        item(key = "activity") {
            InfoCard("Library activity") {
                val parts = buildList {
                    if (report.tracksAddedToLibrary > 0) add("${report.tracksAddedToLibrary} added to library")
                    if (report.playlistsCreated > 0) add("${report.playlistsCreated} playlists created")
                    if (report.songsAddedToPlaylists > 0) add("${report.songsAddedToPlaylists} songs added to playlists")
                }
                Text(
                    text = parts.joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurface,
                )
            }
        }
    }
}

/** Page 2: top tracks, artists, albums, genres, release years, devices, discoveries. */
private fun LazyListScope.topPage(report: WrappedReport) {
    item(key = "headline") { PageHeadline("What defined your year") }

    if (report.topTracks.isNotEmpty()) {
        item(key = "top-tracks-title") { SectionTitle("Top tracks") }
        itemsIndexed(report.topTracks.take(10), key = { _, t -> "tt-${t.trackId}" }) { i, t ->
            Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 7.dp)) {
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
                        text = "${formatDuration(t.seconds)} · ${t.plays} plays",
                        style = MaterialTheme.typography.labelLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
    }

    if (report.topArtists.isNotEmpty()) {
        item(key = "top-artists-title") { SectionTitle("Top artists") }
        item(key = "top-artists") { EntityList(report.topArtists, 5) { formatDuration(it.seconds) } }
    }
    if (report.topAlbums.isNotEmpty()) {
        item(key = "top-albums-title") { SectionTitle("Top albums") }
        item(key = "top-albums") { EntityList(report.topAlbums, 5) { formatDuration(it.seconds) } }
    }
    if (report.topGenres.isNotEmpty()) {
        item(key = "top-genres-title") { SectionTitle("Top genres") }
        item(key = "top-genres") { EntityList(report.topGenres, 5) { "${it.plays} plays" } }
    }
    if (report.topYears.isNotEmpty()) {
        item(key = "top-years-title") { SectionTitle("Top release years") }
        item(key = "top-years") { EntityList(report.topYears, 5) { formatDuration(it.seconds) } }
    }

    if (report.devices.isNotEmpty()) {
        item(key = "devices-title") { SectionTitle("Devices") }
        items(report.devices, key = { "dev-${it.key}" }) { d ->
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 7.dp),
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
        item(key = "discoveries") {
            InfoCard("First discoveries — ${report.discoveries.trackCount} new tracks") {
                LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    items(report.discoveries.artists.take(8), key = { "disc-$it" }) { a ->
                        Text(
                            text = a,
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurface,
                            modifier = Modifier
                                .clip(MuorgShapes.pill)
                                .background(MaterialTheme.colorScheme.surface)
                                .padding(horizontal = 8.dp, vertical = 4.dp),
                        )
                    }
                }
            }
        }
    }
}

/** Page 3: weekly/daily strips, heatmap, hour-of-day and weekday charts. */
private fun LazyListScope.calendarPage(report: WrappedReport) {
    item(key = "headline") { PageHeadline("Your year on repeat") }

    if (report.weekly.isNotEmpty()) {
        item(key = "weekly-title") { SectionTitle("The year, week by week") }
        item(key = "weekly") {
            BarChart(axisLabels(report.weekly.map { it.weekUnix }, report.weekly.map { it.listeningSecs }))
        }
    }
    if (report.daily.isNotEmpty()) {
        item(key = "daily-title") { SectionTitle("Daily listening") }
        item(key = "daily") {
            BarChart(axisLabels(report.daily.map { it.dayUnix }, report.daily.map { it.listeningSecs }))
        }
    }

    if (report.heatmap.isNotEmpty()) {
        item(key = "heat-title") { SectionTitle("When you listen") }
        item(key = "heat") { Heatmap(report) }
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
}

/** 7×24 weekday×hour grid inside a card; cell alpha scales with listening time. */
@Composable
private fun Heatmap(report: WrappedReport) {
    val max = report.heatmap.maxOfOrNull { it.listeningSecs }?.takeIf { it > 0 } ?: 1L
    val byKey = report.heatmap.associate { (it.weekday to it.hour) to it.listeningSecs }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 4.dp)
            .clip(MuorgShapes.card)
            .background(cardBackground)
            .padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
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
        Row(modifier = Modifier.fillMaxWidth().padding(start = 28.dp, top = 4.dp)) {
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
