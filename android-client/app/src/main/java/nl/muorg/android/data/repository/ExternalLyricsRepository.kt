package nl.muorg.android.data.repository

import android.content.Context
import android.content.SharedPreferences
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.serialization.Serializable
import kotlinx.serialization.decodeFromString
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import nl.muorg.android.data.api.CatalogTrack
import nl.muorg.android.data.api.schema.TrackLyrics
import okhttp3.Call
import okhttp3.Callback
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import java.io.IOException
import java.net.URLEncoder
import java.text.Normalizer
import java.util.Locale
import java.util.concurrent.TimeUnit
import javax.inject.Inject
import javax.inject.Singleton
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlin.math.floor

/** The origin shown beside lyrics in the player. */
enum class LyricsSource(val label: String) {
    EMBEDDED("Embedded"),
    LRCLIB("LRCLIB"),
    LASTWAVE("LastWave Lyrics"),
    LYRICS_OVH("lyrics.ovh"),
}

data class ExternalLyricsResult(
    val lyrics: TrackLyrics,
    val source: LyricsSource,
    val matchedDurationSecs: Double? = null,
)

@Serializable
private data class CachedLyrics(
    val lyrics: String,
    val syncFormat: String,
    val trackId: Long,
    val source: String,
    val matchedDurationSecs: Double? = null,
    val savedAt: Long,
)

@Serializable
private data class LyricsCache(
    val entries: Map<String, CachedLyrics> = emptyMap(),
    val negative: Map<String, Long> = emptyMap(),
)

private data class ProviderResponse(
    val status: Int,
    val body: JsonElement?,
)

private class ProviderException(
    message: String,
    val status: Int = 0,
    val retryAfterMs: Long? = null,
) : IOException(message)

private data class Candidate(
    val title: String,
    val artist: String,
    val durationSecs: Double?,
    val body: JsonObject,
)

/**
 * Public lyric providers, deliberately using its own OkHttpClient rather than
 * the authenticated Muorg client. The latter adds the server's bearer token
 * and its offline-mode interceptor; neither belongs on a third-party request.
 */
@Singleton
class ExternalLyricsRepository @Inject constructor(
    @ApplicationContext context: Context,
    private val json: Json,
) {
    private val preferences: SharedPreferences = context.getSharedPreferences(
        "muorg_external_lyrics",
        Context.MODE_PRIVATE,
    )

    // No auth or offline interceptor: this client is only for public providers.
    private val client = OkHttpClient.Builder()
        .connectTimeout(REQUEST_TIMEOUT_SECONDS, TimeUnit.SECONDS)
        .readTimeout(REQUEST_TIMEOUT_SECONDS, TimeUnit.SECONDS)
        .writeTimeout(REQUEST_TIMEOUT_SECONDS, TimeUnit.SECONDS)
        .callTimeout(REQUEST_TIMEOUT_SECONDS, TimeUnit.SECONDS)
        .build()

    private val cacheLock = Any()
    private var memoryCache = LyricsCache()
    private val providerBackoff = mutableMapOf<String, Long>()

    /**
     * Resolve only external providers. Embedded lyrics are fetched by the
     * player first so this repository never needs the authenticated API client.
     */
    suspend fun resolveExternal(
        track: CatalogTrack,
        enabled: Boolean,
        online: Boolean,
    ): ExternalLyricsResult? {
        if (!enabled) return null
        val key = cacheKey(track)
        cachedValue(key)?.let { return it }
        if (!online || cachedNegative(key)) return null

        for (provider in PROVIDERS) {
            val providerKey = "$provider:$key"
            if (isBackedOff(providerKey)) continue
            try {
                val result = tryProvider(track, provider)
                if (result != null) {
                    clearBackoff(providerKey)
                    putPositive(key, result)
                    return result
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: ProviderException) {
                if (error.status == 429) {
                    setBackoff(
                        providerKey,
                        now() + (error.retryAfterMs ?: DEFAULT_RETRY_AFTER_MS).coerceAtMost(NEGATIVE_TTL_MS),
                    )
                }
                // A failed provider must not prevent the next fallback.
            } catch (_: Exception) {
                // Malformed responses and ordinary network failures are misses.
            }
        }
        putNegative(key)
        return null
    }

    private suspend fun tryProvider(
        track: CatalogTrack,
        provider: LyricsSource,
    ): ExternalLyricsResult? {
        val title = track.title?.trim()?.takeIf { it.isNotEmpty() } ?: return null
        val artist = (track.artist ?: track.albumArtist)?.trim()?.takeIf { it.isNotEmpty() } ?: return null
        val simplified = simplifiedTitle(title)
        val titles = listOf(title, simplified).filter { it.isNotEmpty() }.distinct()

        if (provider == LyricsSource.LYRICS_OVH) {
            for (candidateTitle in titles) {
                for (attempt in 0..1) {
                    val response = fetchProviderJson(ovhUrl(artist, candidateTitle), provider)
                    if (response != null) mapOvh(track, response.body)?.let { return it }
                    // lyrics.ovh occasionally returns a transient 404; one
                    // short retry recovers it without delaying other providers.
                    if (attempt == 0) delay(250)
                }
            }
            val searchUrl = "https://api.lyrics.ovh/suggest/${pathSegment(title)}"
            val response = fetchProviderJson(searchUrl, provider)
            val candidates = arrayValues(response?.body?.let { (it as? JsonObject)?.get("data") })
                .mapNotNull { candidateFromOvh(track, it) }
            for (candidate in candidates) {
                val fetched = fetchProviderJson(ovhUrl(candidate.artist, candidate.title), provider)
                mapOvh(track, fetched?.body)?.let { return it }
            }
            return null
        }

        for (candidateTitle in titles) {
            for (includeAlbum in listOf(true, false)) {
                val url = if (provider == LyricsSource.LRCLIB) {
                    lrcLibUrl(track, candidateTitle, includeAlbum)
                } else {
                    lastWaveUrl(track, candidateTitle, includeAlbum)
                }
                val response = fetchProviderJson(url, provider) ?: continue
                val result = if (provider == LyricsSource.LRCLIB) {
                    mapLrcLib(track, response.body)
                } else {
                    mapLastWave(track, response.body)
                }
                val candidate = if (provider == LyricsSource.LRCLIB) {
                    candidateFromLrcLib(track, response.body)
                } else {
                    candidateFromLastWave(track, response.body)
                }
                if (candidate != null && result != null && resultMatchesTrack(track, result)) return result
            }
        }

        // Search recovers inaccurate album tags and title suffixes that make
        // the exact /get endpoint miss.
        val searchUrl = if (provider == LyricsSource.LRCLIB) {
            makeUrl(
                "https://lrclib.net/api/search",
                mapOf("artist_name" to artist, "track_name" to title),
            )
        } else {
            makeUrl("https://clashgram.org/v1/search", mapOf("q" to "$artist $title"))
        }
        val response = fetchProviderJson(searchUrl, provider)
        val values = if (provider == LyricsSource.LRCLIB) {
            arrayValues(response?.body)
        } else {
            arrayValues((response?.body as? JsonObject)?.get("results"))
        }
        val candidates = values.mapNotNull { value ->
            if (provider == LyricsSource.LRCLIB) candidateFromLrcLib(track, value)
            else candidateFromLastWave(track, value)
        }
        for (candidate in candidates) {
            if (provider == LyricsSource.LRCLIB) {
                val result = mapLrcLib(track, candidate.body)
                if (result != null && resultMatchesTrack(track, result)) return result
            } else {
                val params = mutableMapOf(
                    "title" to candidate.title,
                    "artist" to candidate.artist,
                )
                candidate.durationSecs?.let { params["duration"] = it.toString() }
                val fetched = fetchProviderJson(
                    makeUrl("https://clashgram.org/v1/lyrics", params),
                    provider,
                )
                val candidate = fetched?.body?.let { candidateFromLastWave(track, it) }
                val result = if (candidate != null) mapLastWave(track, fetched.body) else null
                if (result != null && resultMatchesTrack(track, result)) return result
            }
        }
        return null
    }

    private suspend fun fetchProviderJson(
        url: String,
        provider: LyricsSource,
    ): ProviderResponse? {
        val requestBuilder = Request.Builder()
            .url(url)
            .header("Accept", "application/json")
        when (provider) {
            LyricsSource.LRCLIB -> requestBuilder.header("Lrclib-Client", CLIENT_ID)
            LyricsSource.LASTWAVE -> requestBuilder.header("X-Client-ID", CLIENT_ID)
            else -> Unit
        }
        val response = awaitCall(requestBuilder.build())
        try {
            val status = response.code
            val rawBody = response.body.string()
            val body = runCatching {
                if (rawBody.isNullOrBlank()) null else json.parseToJsonElement(rawBody)
            }.getOrNull()
            if (status == 404) return null
            if (status == 429) {
                val retryAfter = response.header("Retry-After")?.toLongOrNull()
                throw ProviderException(
                    "Rate limited",
                    status,
                    if (retryAfter != null) retryAfter.coerceAtLeast(0) * 1000 else DEFAULT_RETRY_AFTER_MS,
                )
            }
            if (status !in 200..299) throw ProviderException("HTTP $status", status)
            return ProviderResponse(status, body)
        } finally {
            response.close()
        }
    }

    private suspend fun awaitCall(request: Request): Response =
        suspendCancellableCoroutine { continuation ->
            val call = client.newCall(request)
            continuation.invokeOnCancellation { call.cancel() }
            call.enqueue(object : Callback {
                override fun onFailure(call: Call, e: IOException) {
                    if (continuation.isCancelled) return
                    continuation.resumeWithException(e)
                }

                override fun onResponse(call: Call, response: Response) {
                    if (continuation.isCancelled) {
                        response.close()
                        return
                    }
                    continuation.resume(response)
                }
            })
        }

    private fun mapLrcLib(track: CatalogTrack, body: JsonElement?): ExternalLyricsResult? {
        val record = body as? JsonObject ?: return null
        val synced = record.text("syncedLyrics")
        val plain = record.text("plainLyrics")
        return makeResult(
            track,
            LyricsSource.LRCLIB,
            synced ?: plain,
            synced != null,
            record.number("duration"),
        )
    }

    private fun mapLastWave(track: CatalogTrack, body: JsonElement?): ExternalLyricsResult? {
        val record = body as? JsonObject ?: return null
        val synced = record.text("syncedLyrics")
        val plain = record.text("plainLyrics")
        val lines = arrayValues(record.get("lines"))
        val lineLrc = if (lines.isEmpty()) null else lines.mapNotNull { value ->
            val line = value as? JsonObject ?: return@mapNotNull null
            val start = line.nonnegativeNumber("start") ?: return@mapNotNull null
            val lineText = line.text("text") ?: return@mapNotNull null
            "${lrcTimestamp(start / 1000)}$lineText"
        }.joinToString("\n").takeIf { it.isNotEmpty() }
        val durationMs = record.number("durationMs")
        val duration = durationMs?.div(1000) ?: record.number("duration")
        return makeResult(
            track,
            LyricsSource.LASTWAVE,
            lineLrc ?: synced ?: plain,
            synced != null || lineLrc != null,
            duration,
        )
    }

    private fun mapOvh(track: CatalogTrack, body: JsonElement?): ExternalLyricsResult? {
        val record = body as? JsonObject ?: return null
        return makeResult(track, LyricsSource.LYRICS_OVH, record.text("lyrics"), false)
    }

    private fun makeResult(
        track: CatalogTrack,
        source: LyricsSource,
        lyrics: String?,
        synced: Boolean,
        matchedDurationSecs: Double? = null,
    ): ExternalLyricsResult? {
        val value = lyrics?.trim()?.takeIf { it.isNotEmpty() } ?: return null
        val hasTimestamps = LRC_TIMESTAMP.containsMatchIn(value)
        return ExternalLyricsResult(
            lyrics = TrackLyrics(
                lyrics = value,
                syncFormat = if (synced || hasTimestamps) "lrc" else "plain",
                trackId = track.id.toLong(),
            ),
            source = source,
            matchedDurationSecs = matchedDurationSecs,
        )
    }

    private fun candidateFromLrcLib(track: CatalogTrack, value: JsonElement?): Candidate? {
        val record = value as? JsonObject ?: return null
        val title = record.text("trackName") ?: record.text("name") ?: record.text("title") ?: return null
        val artist = record.text("artistName") ?: record.text("artist") ?: return null
        val duration = record.number("duration")
        if (!titleMatches(title, track.title ?: "") ||
            !artistMatches(artist, track.artist ?: track.albumArtist ?: "") ||
            !durationMatches(duration, track.durationSecs, record.text("syncedLyrics") != null)
        ) return null
        return Candidate(title, artist, duration, record)
    }

    private fun candidateFromLastWave(track: CatalogTrack, value: JsonElement?): Candidate? {
        val record = value as? JsonObject ?: return null
        val title = record.text("title") ?: record.text("name") ?: record.text("trackName") ?: return null
        val artist = record.text("artist") ?: record.text("artistName") ?: return null
        val durationMs = record.number("durationMs")
        val duration = durationMs?.div(1000) ?: record.number("duration")
        val synced = record.text("syncedLyrics") != null || arrayValues(record.get("lines")).isNotEmpty()
        if (!titleMatches(title, track.title ?: "") ||
            !artistMatches(artist, track.artist ?: track.albumArtist ?: "") ||
            !durationMatches(duration, track.durationSecs, synced)
        ) return null
        return Candidate(title, artist, duration, record)
    }

    private fun candidateFromOvh(track: CatalogTrack, value: JsonElement): Candidate? {
        val record = value as? JsonObject ?: return null
        val title = record.text("title") ?: record.text("title_short") ?: return null
        val artist = (record.get("artist") as? JsonObject)?.text("name") ?: return null
        val duration = record.number("duration")
        if (!titleMatches(title, track.title ?: "") ||
            !artistMatches(artist, track.artist ?: track.albumArtist ?: "") ||
            !durationMatches(duration, track.durationSecs, false)
        ) return null
        return Candidate(title, artist, duration, record)
    }

    private fun lrcLibUrl(track: CatalogTrack, title: String, includeAlbum: Boolean): String {
        val params = mutableMapOf(
            "artist_name" to (track.artist ?: track.albumArtist).orEmpty(),
            "track_name" to title,
        )
        if (includeAlbum) track.album?.takeIf { it.isNotBlank() }?.let { params["album_name"] = it }
        track.durationSecs?.let { params["duration"] = Math.round(it).toString() }
        return makeUrl("https://lrclib.net/api/get", params)
    }

    private fun lastWaveUrl(track: CatalogTrack, title: String, includeAlbum: Boolean): String {
        val params = mutableMapOf(
            "artist_name" to (track.artist ?: track.albumArtist).orEmpty(),
            "track_name" to title,
        )
        if (includeAlbum) track.album?.takeIf { it.isNotBlank() }?.let { params["album_name"] = it }
        track.durationSecs?.let { params["duration"] = Math.round(it).toString() }
        return makeUrl("https://clashgram.org/api/get", params)
    }

    private fun ovhUrl(artist: String, title: String): String =
        "https://api.lyrics.ovh/v1/${pathSegment(artist)}/${pathSegment(title)}"

    private fun makeUrl(base: String, params: Map<String, String>): String =
        base.toHttpUrl().newBuilder().apply {
            params.forEach { (key, value) -> addQueryParameter(key, value) }
        }.build().toString()

    private fun pathSegment(value: String): String =
        URLEncoder.encode(value, "UTF-8").replace("+", "%20")

    private fun cacheKey(track: CatalogTrack): String = listOf(
        track.id.toString(),
        normalize(track.title.orEmpty()),
        normalize(track.artist ?: track.albumArtist ?: ""),
        track.durationSecs?.let { String.format(Locale.ROOT, "%.3f", it) } ?: "unknown",
    ).joinToString(":")

    private fun cachedValue(key: String): ExternalLyricsResult? {
        val entry = readCache().entries[key] ?: return null
        val source = LyricsSource.entries.firstOrNull { it.name == entry.source } ?: return null
        return ExternalLyricsResult(
            lyrics = TrackLyrics(entry.lyrics, entry.syncFormat, entry.trackId),
            source = source,
            matchedDurationSecs = entry.matchedDurationSecs,
        )
    }

    private fun cachedNegative(key: String): Boolean {
        val cache = readCache()
        val until = cache.negative[key] ?: return false
        if (until > now()) return true
        updateCache { it.copy(negative = it.negative - key) }
        return false
    }

    private fun putPositive(key: String, result: ExternalLyricsResult) {
        val entry = CachedLyrics(
            lyrics = result.lyrics.lyrics,
            syncFormat = result.lyrics.syncFormat,
            trackId = result.lyrics.trackId,
            source = result.source.name,
            matchedDurationSecs = result.matchedDurationSecs,
            savedAt = now(),
        )
        updateCache { cache ->
            val entries = (cache.entries + (key to entry)).toList()
                .sortedByDescending { it.second.savedAt }
                .take(MAX_CACHE_ENTRIES)
                .associate { it.first to it.second }
            cache.copy(entries = entries, negative = cache.negative - key)
        }
    }

    private fun putNegative(key: String) {
        updateCache { it.copy(negative = it.negative + (key to (now() + NEGATIVE_TTL_MS))) }
    }

    private fun readCache(): LyricsCache = synchronized(cacheLock) {
        try {
            val raw = preferences.getString(CACHE_KEY, null)
            if (raw != null) memoryCache = json.decodeFromString(raw)
        } catch (_: Exception) {
            // Storage can be unavailable in restricted webviews/devices. The
            // in-memory cache still avoids repeated requests for this session.
        }
        memoryCache
    }

    private fun updateCache(block: (LyricsCache) -> LyricsCache): LyricsCache =
        synchronized(cacheLock) {
            val next = block(readCache())
            memoryCache = next
            try {
                preferences.edit().putString(CACHE_KEY, json.encodeToString(next)).apply()
            } catch (_: Exception) {
                // Keep the in-memory value even if persistent storage fails.
            }
            next
        }

    private fun isBackedOff(key: String): Boolean = synchronized(cacheLock) {
        val until = providerBackoff[key] ?: return@synchronized false
        if (until > now()) return@synchronized true
        providerBackoff.remove(key)
        false
    }

    private fun setBackoff(key: String, until: Long) = synchronized(cacheLock) {
        providerBackoff[key] = until
    }

    private fun clearBackoff(key: String) = synchronized(cacheLock) {
        providerBackoff.remove(key)
    }

    private fun now(): Long = System.currentTimeMillis()

    private fun JsonObject.text(key: String): String? =
        (get(key) as? JsonPrimitive)?.content?.trim()?.takeIf { it.isNotEmpty() }

    private fun JsonObject.number(key: String): Double? =
        (get(key) as? JsonPrimitive)?.content?.toDoubleOrNull()?.takeIf { it.isFinite() && it > 0 }

    private fun JsonObject.nonnegativeNumber(key: String): Double? =
        (get(key) as? JsonPrimitive)?.content?.toDoubleOrNull()?.takeIf { it.isFinite() && it >= 0 }

    private fun arrayValues(value: JsonElement?): List<JsonElement> =
        (value as? JsonArray)?.toList().orEmpty()

    private fun normalize(value: String): String = Normalizer.normalize(value, Normalizer.Form.NFKD)
        .replace(Regex("\\p{InCombiningDiacriticalMarks}+"), "")
        .lowercase(Locale.ROOT)
        .replace("&", " and ")
        .replace(Regex("[^\\p{L}\\p{N}]+"), " ")
        .trim()
        .replace(Regex("\\s+"), " ")

    private fun simplifiedTitle(title: String): String {
        val withoutParentheses = title.replace(Regex("\\s*\\([^)]*\\)"), "").trim()
        return withoutParentheses.split(Regex("\\s+-\\s+"))[0].trim()
    }

    private fun titleMatches(candidate: String, expected: String): Boolean {
        val a = normalize(candidate)
        val b = normalize(expected)
        if (a.isEmpty() || b.isEmpty()) return candidate.trim() == expected.trim()
        return a == b || (b.length > 3 && a.startsWith("$b "))
    }

    private fun artistMatches(candidate: String, expected: String): Boolean {
        val a = normalize(candidate)
        val b = normalize(expected)
        if (a.isEmpty() || b.isEmpty()) return candidate.trim() == expected.trim()
        return a == b || a.contains(b) || b.contains(a)
    }

    private fun durationMatches(candidate: Double?, expected: Double?, synced: Boolean): Boolean {
        if (candidate == null || expected == null) return true
        val tolerance = if (synced) 3.0 else 15.0
        return kotlin.math.abs(candidate - expected) <= tolerance
    }

    private fun resultMatchesTrack(track: CatalogTrack, result: ExternalLyricsResult): Boolean =
        durationMatches(
            result.matchedDurationSecs,
            track.durationSecs,
            result.lyrics.syncFormat == "lrc",
        )

    private fun lrcTimestamp(seconds: Double): String {
        val value = seconds.coerceAtLeast(0.0)
        val mins = floor(value / 60).toInt()
        val secs = floor(value % 60).toInt()
        val hundredths = floor((value % 1) * 100).toInt()
        return String.format(Locale.ROOT, "[%02d:%02d.%02d]", mins, secs, hundredths)
    }

    private companion object {
        const val CACHE_KEY = "cache_v1"
        const val CLIENT_ID = "Muorg/1.0"
        const val REQUEST_TIMEOUT_SECONDS = 10L
        const val MAX_CACHE_ENTRIES = 100
        const val NEGATIVE_TTL_MS = 6 * 60 * 60 * 1000L
        const val DEFAULT_RETRY_AFTER_MS = 60_000L
        val LRC_TIMESTAMP = Regex("(?m)^\\s*\\[\\d{1,2}:\\d{2}(?:\\.\\d{1,3})?\\]")
        val PROVIDERS = listOf(LyricsSource.LRCLIB, LyricsSource.LASTWAVE, LyricsSource.LYRICS_OVH)
    }
}
