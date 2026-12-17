package nl.muorg.android.data

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import nl.muorg.android.data.api.bodyOrThrow
import nl.muorg.android.data.api.orThrow
import nl.muorg.android.data.api.schema.MuorgApi
import nl.muorg.android.data.api.schema.RatingBody
import nl.muorg.android.data.api.schema.RecordPlayBody
import nl.muorg.android.data.api.schema.WrappedDay
import nl.muorg.android.data.api.schema.WrappedDiscoveries
import nl.muorg.android.data.api.schema.WrappedHeatCell
import nl.muorg.android.data.api.schema.WrappedHourBucket
import nl.muorg.android.data.api.schema.WrappedRatings
import nl.muorg.android.data.api.schema.WrappedReport
import nl.muorg.android.data.api.schema.WrappedStreak
import nl.muorg.android.data.api.schema.WrappedTotals
import nl.muorg.android.data.api.schema.WrappedWeek
import nl.muorg.android.data.api.schema.WrappedWeekdayBucket
import nl.muorg.android.data.preferences.AppPreferences
import java.util.Calendar
import java.util.UUID
import javax.inject.Inject
import javax.inject.Singleton

private val Context.wrappedLogStore: DataStore<Preferences> by preferencesDataStore(name = "muorg_wrapped_log")

private val KEY_EVENTS = stringPreferencesKey("pending_events")
private const val LOG_LIMIT = 500

/** One locally recorded play or rating, awaiting (or surviving) server sync. */
@Serializable
data class LocalEvent(
    val eventId: String,
    val type: String, // "play" | "rating"
    val trackId: Long,
    /** Unix seconds when the event happened on this device. */
    val ts: Long,
    val durationSecs: Long? = null,
    val deviceName: String? = null,
    val rating: Long? = null,
)

data class CombinedWrapped(
    val report: WrappedReport,
    /** "server" = server report (plus local merge), "local" = local log only. */
    val source: String,
    /** Unsynced local events merged into this report. */
    val pendingCount: Int,
)

/**
 * Local event log + combined Wrapped (2027+).
 *
 * Every play and rating is appended to a DataStore-backed log with a
 * client-generated [LocalEvent.eventId] before (or instead of) going to the
 * server. Pending events sync through the regular endpoints carrying
 * `client_event_id`, which the server dedups — retries are safe and nothing
 * double-counts. On a device that never connects to an online server, the
 * log alone feeds the Wrapped via the local-only fallback in
 * [getCombinedWrapped].
 */
@Singleton
class WrappedLog @Inject constructor(
    @ApplicationContext private val context: Context,
    private val api: MuorgApi,
    private val preferences: AppPreferences,
) {
    private val json = Json { ignoreUnknownKeys = true }
    private val lock = Mutex()

    private suspend fun readLog(): List<LocalEvent> = lock.withLock {
        val raw = context.wrappedLogStore.data.first()[KEY_EVENTS] ?: return@withLock emptyList()
        runCatching { json.decodeFromString<List<LocalEvent>>(raw) }.getOrDefault(emptyList())
    }

    private suspend fun writeLog(events: List<LocalEvent>) = lock.withLock {
        context.wrappedLogStore.edit { prefs ->
            prefs[KEY_EVENTS] = json.encodeToString(events.takeLast(LOG_LIMIT))
        }
    }

    /** Append a play to the local log. Returns the event id (sent as client_event_id on sync). */
    suspend fun logPlay(trackId: Long, deviceName: String? = null, durationSecs: Long? = null): String {
        val eventId = UUID.randomUUID().toString()
        val events = readLog()
        writeLog(events + LocalEvent(eventId, "play", trackId, System.currentTimeMillis() / 1000, durationSecs, deviceName))
        return eventId
    }

    /** Append a rating change to the local log. Returns the event id. */
    suspend fun logRating(trackId: Long, rating: Long?): String {
        val eventId = UUID.randomUUID().toString()
        val events = readLog()
        writeLog(events + LocalEvent(eventId, "rating", trackId, System.currentTimeMillis() / 1000, rating = rating))
        return eventId
    }

    /** Events not yet known to be on the server. */
    suspend fun pendingEvents(): List<LocalEvent> = readLog()

    private var syncing = false

    /**
     * Push every logged event to the server, oldest first, tagging each with
     * its `client_event_id` so the server dedups replays. Successfully synced
     * events are dropped from the log (the server now owns them); failures
     * stay for the next attempt. No-op when no server is configured.
     */
    suspend fun syncPendingEvents() {
        if (syncing) return
        if (preferences.serverUrlState.value.isBlank()) return
        syncing = true
        try {
            val remaining = mutableListOf<LocalEvent>()
            for (ev in readLog()) {
                val ok = when (ev.type) {
                    "play" -> runCatching {
                        api.recordPlay(ev.trackId, RecordPlayBody(deviceName = ev.deviceName, clientEventId = ev.eventId))
                            .orThrow("POST /api/tracks/${ev.trackId}/play")
                    }.isSuccess
                    else -> runCatching {
                        api.setRating(ev.trackId, RatingBody(rating = ev.rating, clientEventId = ev.eventId))
                            .orThrow("POST /api/tracks/${ev.trackId}/rating")
                    }.isSuccess
                }
                if (!ok) remaining.add(ev)
            }
            writeLog(remaining)
        } finally {
            syncing = false
        }
    }

    /**
     * The Wrapped for [year], combined to the best of this device's ability:
     * the server report with this device's unsynced local events merged in, or
     * — when no server is reachable — a report built from the local log alone.
     */
    suspend fun getCombinedWrapped(year: Int, profiles: List<Long>? = null): CombinedWrapped {
        val local = readLog().filter { it.ts >= yearStart(year) && it.ts < yearStart(year + 1) }
        var report: WrappedReport? = null
        if (preferences.serverUrlState.value.isNotBlank()) {
            report = runCatching {
                api.getWrapped(year.toLong(), profiles?.joinToString(","))
                    .bodyOrThrow("GET /api/stats/wrapped")
            }.getOrNull()
            if (report != null) syncPendingEvents()
        }
        // `report` is assigned inside a lambda above, so it cannot be smart-cast;
        // bind the non-null value to a val instead.
        val base = report ?: return CombinedWrapped(localOnlyReport(year, local), "local", local.size)
        // Merge this device's unsynced events into the time-based sections.
        // Top lists and discoveries stay server-side: merging them needs
        // catalog metadata the report does not carry.
        var r = base
        for (ev in local) {
            r = if (ev.type == "play") mergePlay(r, ev) else mergeRating(r, ev)
        }
        return CombinedWrapped(r, "server", local.size)
    }

    private fun mergePlay(r: WrappedReport, ev: LocalEvent): WrappedReport {
        val secs = ev.durationSecs ?: 0L
        val cal = Calendar.getInstance().apply { timeInMillis = ev.ts * 1000 }
        val day = ev.ts - (ev.ts % DAY_SECS)
        val week = day - (day % WEEK_SECS)
        val hour = cal.get(Calendar.HOUR_OF_DAY).toLong()
        val weekday = (cal.get(Calendar.DAY_OF_WEEK) - 1).toLong() // server: 0 = Sunday
        return r.copy(
            totals = r.totals.copy(plays = r.totals.plays + 1, listeningSecs = r.totals.listeningSecs + secs),
            daily = bump(r.daily, { it.dayUnix == day }, { it.copy(plays = it.plays + 1, listeningSecs = it.listeningSecs + secs) }) { WrappedDay(dayUnix = day, plays = 1, listeningSecs = secs) }
                .sortedBy { it.dayUnix },
            weekly = bump(r.weekly, { it.weekUnix == week }, { it.copy(plays = it.plays + 1, listeningSecs = it.listeningSecs + secs) }) { WrappedWeek(weekUnix = week, plays = 1, listeningSecs = secs) }
                .sortedBy { it.weekUnix },
            hours = bump(r.hours, { it.hour == hour }, { it.copy(plays = it.plays + 1, listeningSecs = it.listeningSecs + secs) }) { WrappedHourBucket(hour = hour, plays = 1, listeningSecs = secs) }
                .sortedBy { it.hour },
            weekdays = bump(r.weekdays, { it.weekday == weekday }, { it.copy(plays = it.plays + 1, listeningSecs = it.listeningSecs + secs) }) { WrappedWeekdayBucket(weekday = weekday, plays = 1, listeningSecs = secs) }
                .sortedBy { it.weekday },
            heatmap = bumpHeat(r.heatmap, weekday, hour, secs),
        )
    }

    private fun mergeRating(r: WrappedReport, ev: LocalEvent): WrappedReport {
        if (ev.rating == null) return r
        return r.copy(
            ratings = r.ratings.copy(
                events = r.ratings.events + 1,
                fiveStars = r.ratings.fiveStars + if (ev.rating == 5L) 1 else 0,
            ),
        )
    }

    private fun <T> bump(rows: List<T>, match: (T) -> Boolean, update: (T) -> T, make: () -> T): List<T> {
        val i = rows.indexOfFirst(match)
        return if (i < 0) rows + make() else rows.toMutableList().apply { set(i, update(rows[i])) }
    }

    private fun bumpHeat(rows: List<WrappedHeatCell>, weekday: Long, hour: Long, secs: Long): List<WrappedHeatCell> {
        val i = rows.indexOfFirst { it.weekday == weekday && it.hour == hour }
        return if (i >= 0) rows.toMutableList().apply { set(i, rows[i].copy(listeningSecs = rows[i].listeningSecs + secs)) }
        else rows + WrappedHeatCell(hour = hour, weekday = weekday, listeningSecs = secs)
    }

    private fun localOnlyReport(year: Int, localInYear: List<LocalEvent>): WrappedReport {
        var r = WrappedReport(
            daily = emptyList(), devices = emptyList(),
            discoveries = WrappedDiscoveries(albums = emptyList(), artists = emptyList(), genres = emptyList(), trackCount = 0),
            heatmap = emptyList(), hours = emptyList(), playlistsCreated = 0,
            ratings = WrappedRatings(events = 0, fiveStars = 0, averageRating = null),
            songsAddedToPlaylists = 0,
            streak = WrappedStreak(bestDaySecs = 0, longestRunDays = 0, bestDayUnix = null),
            topAlbums = emptyList(), topArtists = emptyList(), topGenres = emptyList(),
            topTracks = emptyList(), topYears = emptyList(),
            totals = WrappedTotals(distinctAlbums = 0, distinctArtists = 0, distinctTracks = 0, listeningSecs = 0, plays = 0),
            tracksAddedToLibrary = 0, weekdays = emptyList(), weekly = emptyList(), year = year.toLong(),
        )
        for (ev in localInYear) {
            if (ev.type == "play") r = mergePlay(r, ev)
        }
        return r.copy(
            totals = r.totals.copy(
                distinctTracks = localInYear.filter { it.type == "play" }.map { it.trackId }.toSet().size.toLong(),
            ),
        )
    }

    companion object {
        private const val DAY_SECS = 86_400L
        private const val WEEK_SECS = 7 * DAY_SECS

        private fun yearStart(year: Int): Long {
            val cal = Calendar.getInstance().apply {
                set(year, Calendar.JANUARY, 1, 0, 0, 0)
                set(Calendar.MILLISECOND, 0)
            }
            return cal.timeInMillis / 1000
        }
    }
}
