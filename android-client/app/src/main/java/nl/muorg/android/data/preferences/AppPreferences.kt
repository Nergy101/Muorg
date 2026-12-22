package nl.muorg.android.data.preferences

import android.content.Context
import android.os.Build
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.core.stringSetPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import javax.inject.Inject
import javax.inject.Singleton

private val Context.dataStore: DataStore<Preferences> by preferencesDataStore(name = "muorg_prefs")

@Singleton
class AppPreferences @Inject constructor(
    @ApplicationContext private val context: Context,
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    companion object {
        private val KEY_SERVER_URL = stringPreferencesKey("server_url")
        private val KEY_API_KEY = stringPreferencesKey("api_key")
        private val KEY_CONTINUOUS_PLAYBACK = booleanPreferencesKey("continuous_playback")
        private val KEY_DEFAULT_SORT = stringPreferencesKey("default_sort")
        private val KEY_MUSIC_MODE = stringPreferencesKey("music_mode")
        private val KEY_LOCAL_FOLDER_URIS = stringSetPreferencesKey("local_folder_uris")
        private val KEY_FAVORITES = stringSetPreferencesKey("favorites")
        private val KEY_USE_TRUE_BLACK = booleanPreferencesKey("use_true_black")
        private val KEY_PLAYERBAR_TAP_OPENS_PLAYER = booleanPreferencesKey("playerbar_tap_opens_player")
        private val KEY_PINNED_PLAYLISTS = stringSetPreferencesKey("pinned_playlists")
        private val KEY_ALBUM_VIEW_STYLE = stringPreferencesKey("album_view_style")
        private val KEY_PLAYLIST_VIEW_STYLE = stringPreferencesKey("playlist_view_style")
        private val KEY_PLAYLIST_SORT = stringPreferencesKey("playlist_sort")
        private val KEY_SORT_ASCENDING = booleanPreferencesKey("sort_ascending")
        private val KEY_MATERIAL_YOU = booleanPreferencesKey("material_you")
        private val KEY_MATERIAL_YOU_OVERRIDE = booleanPreferencesKey("material_you_override")
        private val KEY_DEVICE_NAME = stringPreferencesKey("device_name")
        private val KEY_OFFLINE_MODE = booleanPreferencesKey("offline_mode")
        private val KEY_ONLINE_LYRICS_ENABLED = booleanPreferencesKey("online_lyrics_enabled")
        private val KEY_DOWNLOAD_MOBILE_DATA = booleanPreferencesKey("download_mobile_data")
        private val KEY_SLEEP_TIMER_ENABLED = booleanPreferencesKey("sleep_timer_enabled")
        private val KEY_REDUCE_MOTION = booleanPreferencesKey("reduce_motion")
        private val KEY_OPEN_ON_LAST_TAB = booleanPreferencesKey("open_on_last_tab")
        private val KEY_AUTO_CACHE_ENABLED = booleanPreferencesKey("auto_cache_enabled")
        private val KEY_AUTO_CACHE_MAX_BYTES = longPreferencesKey("auto_cache_max_bytes")
        private val KEY_BACKUP_BEFORE_WRITE = booleanPreferencesKey("backup_before_write")
        private val KEY_APPLY_FROM_PATH = booleanPreferencesKey("apply_from_path")
        private val KEY_LAST_TAB = stringPreferencesKey("last_tab")
        // NER-326: the listening profile chosen per server (profiles are
        // server-specific). The id only counts when the server matches.
        private val KEY_ACTIVE_PROFILE_ID = longPreferencesKey("active_profile_id")
        private val KEY_ACTIVE_PROFILE_SERVER = stringPreferencesKey("active_profile_server")
        private val KEY_HOME_SECTIONS = stringPreferencesKey("home_sections")
        private val KEY_XMAS_MODE = stringPreferencesKey("xmas_mode")

        /** Every Home shelf id, in the default order. */
        val HOME_SECTION_IDS = listOf("recommended", "mixes", "most", "recent")
    }

    val serverUrl: Flow<String> = context.dataStore.data
        .map { prefs -> prefs[KEY_SERVER_URL] ?: "" }

    val apiKey = context.dataStore.data
        .map { prefs -> prefs[KEY_API_KEY] ?: "" }

    // Eagerly-cached StateFlows for synchronous reads in OkHttp interceptors.
    val serverUrlState: StateFlow<String> = serverUrl.stateIn(scope, SharingStarted.Eagerly, "")
    val apiKeyState: StateFlow<String> = apiKey.stateIn(scope, SharingStarted.Eagerly, "")

    /**
     * The name this device reports with every play it records. Required: it
     * defaults to the device's own model name and the user may change it, but
     * it never falls back to empty.
     */
    val deviceName: Flow<String> = context.dataStore.data
        .map { prefs -> prefs[KEY_DEVICE_NAME]?.takeIf { it.isNotBlank() } ?: Build.MODEL }

    // Eagerly-cached StateFlow for synchronous reads on the playback path.
    val deviceNameState: StateFlow<String> = deviceName.stateIn(scope, SharingStarted.Eagerly, Build.MODEL)

    /** Offline mode: the queue is built only from downloaded files. */
    val offlineMode: Flow<Boolean> = context.dataStore.data
        .map { prefs -> prefs[KEY_OFFLINE_MODE] ?: false }

    // Eagerly-cached StateFlow for the synchronous read in the OkHttp
    // interceptor that blocks every network call while offline mode is on.
    val offlineModeState: StateFlow<Boolean> = offlineMode.stateIn(scope, SharingStarted.Eagerly, false)

    /** Fetch missing lyrics from public providers when the device is online. Off by default. */
    val onlineLyricsEnabled: Flow<Boolean> = context.dataStore.data
        .map { prefs -> prefs[KEY_ONLINE_LYRICS_ENABLED] ?: false }

    /** Allow playlist downloads over mobile data; Wi-Fi only by default. */
    val downloadMobileData: Flow<Boolean> = context.dataStore.data
        .map { prefs -> prefs[KEY_DOWNLOAD_MOBILE_DATA] ?: false }

    /** Sleep timer feature switch (off by default): hides the sleep timer in
     *  the maximized player and the queue. */
    val sleepTimerEnabled: Flow<Boolean> = context.dataStore.data
        .map { it[KEY_SLEEP_TIMER_ENABLED] ?: false }

    val reduceMotion: Flow<Boolean> = context.dataStore.data
        .map { it[KEY_REDUCE_MOTION] ?: false }

    val openOnLastTab: Flow<Boolean> = context.dataStore.data
        .map { it[KEY_OPEN_ON_LAST_TAB] ?: true }

    /** Automatic offline caching of played tracks, off by default. */
    val autoCacheEnabled: Flow<Boolean> = context.dataStore.data
        .map { it[KEY_AUTO_CACHE_ENABLED] ?: false }

    /** Storage cap for automatic caching (manual playlist/album downloads are
     *  not counted against it). */
    val autoCacheMaxBytes: Flow<Long> = context.dataStore.data
        .map { it[KEY_AUTO_CACHE_MAX_BYTES] ?: (2L * 1024 * 1024 * 1024) }

    val backupBeforeWrite: Flow<Boolean> = context.dataStore.data
        .map { it[KEY_BACKUP_BEFORE_WRITE] ?: false }

    val applyFromPath: Flow<Boolean> = context.dataStore.data
        .map { it[KEY_APPLY_FROM_PATH] ?: false }

    /** Last visited bottom-nav tab, for the "open on last tab" setting. */
    val lastTab: Flow<String> = context.dataStore.data
        .map { it[KEY_LAST_TAB] ?: "home" }

    val playerBarTapOpensPlayer: Flow<Boolean> = context.dataStore.data
        .map { it[KEY_PLAYERBAR_TAP_OPENS_PLAYER] ?: true }

    /** "grid" or "list". A saved "tracks" (a layout that no longer exists) reads as the covers grid. */
    val albumViewStyle: Flow<String> = context.dataStore.data
        .map { if (it[KEY_ALBUM_VIEW_STYLE] == "list") "list" else "grid" }

    val playlistViewStyle: Flow<String> = context.dataStore.data
        .map { it[KEY_PLAYLIST_VIEW_STYLE] ?: "tracks" }

    val sortAscending: Flow<Boolean> = context.dataStore.data
        .map { it[KEY_SORT_ASCENDING] ?: true }

    /** The playlist screen's order-by field, as a [nl.muorg.android.ui.screen.playlist.PlaylistSortMode] name. */
    val playlistSort: Flow<String> = context.dataStore.data
        .map { prefs -> prefs[KEY_PLAYLIST_SORT] ?: "PLAYLIST_ORDER" }

    val materialYou: Flow<Boolean> = context.dataStore.data
        .map { it[KEY_MATERIAL_YOU] ?: false }

    /** Material You wins over the colours taken from album covers. Only meaningful with [materialYou] on. */
    val materialYouOverride: Flow<Boolean> = context.dataStore.data
        .map { it[KEY_MATERIAL_YOU_OVERRIDE] ?: false }

    val continuousPlayback: Flow<Boolean> = context.dataStore.data
        .map { prefs -> prefs[KEY_CONTINUOUS_PLAYBACK] ?: true }

    val defaultSort: Flow<String> = context.dataStore.data
        .map { prefs -> prefs[KEY_DEFAULT_SORT] ?: "BY_ALBUM" }

    val musicMode: Flow<String> = context.dataStore.data
        .map { it[KEY_MUSIC_MODE] ?: "remote" }

    val localFolderUris: Flow<Set<String>> = context.dataStore.data
        .map { it[KEY_LOCAL_FOLDER_URIS] ?: emptySet() }

    /** Playlist ids the user pinned; pinned playlists sort to the front. */
    val pinnedPlaylists: Flow<Set<Int>> = context.dataStore.data
        .map { prefs -> (prefs[KEY_PINNED_PLAYLISTS] ?: emptySet()).mapNotNull(String::toIntOrNull).toSet() }

    suspend fun togglePinnedPlaylist(id: Int) = context.dataStore.edit { prefs ->
        val current = prefs[KEY_PINNED_PLAYLISTS] ?: emptySet()
        val key = id.toString()
        prefs[KEY_PINNED_PLAYLISTS] = if (key in current) current - key else current + key
    }

    val favorites: Flow<Set<String>> = context.dataStore.data
        .map { it[KEY_FAVORITES] ?: emptySet() }

    val useTrueBlack: Flow<Boolean> = context.dataStore.data
        .map { it[KEY_USE_TRUE_BLACK] ?: false }

    /** X-mas styling mode: "auto" (festive window Dec 10 – Jan 10), "on" or "off". */
    val xmasMode: Flow<String> = context.dataStore.data
        .map { it[KEY_XMAS_MODE] ?: "auto" }

    suspend fun setXmasMode(mode: String) {
        context.dataStore.edit { it[KEY_XMAS_MODE] = mode }
    }

    suspend fun setUseTrueBlack(enabled: Boolean) {
        context.dataStore.edit { prefs -> prefs[KEY_USE_TRUE_BLACK] = enabled }
    }

    suspend fun toggleFavorite(trackId: String) = context.dataStore.edit { prefs ->
        val current = prefs[KEY_FAVORITES] ?: emptySet()
        prefs[KEY_FAVORITES] = if (trackId in current) current - trackId else current + trackId
    }

    /**
     * Replace the whole favorites set. Used to hydrate the set from the
     * server's Favorites playlist, which is the source of truth in server
     * mode — the same seeding the web and desktop clients do on load.
     */
    suspend fun setFavorites(trackIds: Set<String>): Unit {
        context.dataStore.edit { prefs ->
            prefs[KEY_FAVORITES] = trackIds
        }
    }

    suspend fun setMusicMode(mode: String) = context.dataStore.edit { it[KEY_MUSIC_MODE] = mode }

    suspend fun addLocalFolderUri(uri: String) = context.dataStore.edit {
        it[KEY_LOCAL_FOLDER_URIS] = (it[KEY_LOCAL_FOLDER_URIS] ?: emptySet()) + uri
    }

    suspend fun removeLocalFolderUri(uri: String) = context.dataStore.edit {
        it[KEY_LOCAL_FOLDER_URIS] = (it[KEY_LOCAL_FOLDER_URIS] ?: emptySet()) - uri
    }

    suspend fun setContinuousPlayback(enabled: Boolean) {
        context.dataStore.edit { prefs -> prefs[KEY_CONTINUOUS_PLAYBACK] = enabled }
    }

    suspend fun setDefaultSort(sort: String) {
        context.dataStore.edit { prefs -> prefs[KEY_DEFAULT_SORT] = sort }
    }

    suspend fun saveCredentials(serverUrl: String, apiKey: String) {
        context.dataStore.edit { prefs ->
            prefs[KEY_SERVER_URL] = serverUrl.trimEnd('/')
            prefs[KEY_API_KEY] = apiKey.trim()
        }
    }

    /** The stored listening-profile id for the current server, or null (NER-326). */
    val activeProfileForCurrentServer: Flow<Long?> = context.dataStore.data
        .map { prefs ->
            val server = prefs[KEY_ACTIVE_PROFILE_SERVER]
            val id = prefs[KEY_ACTIVE_PROFILE_ID]
            if (server != null && id != null && server == prefs[KEY_SERVER_URL]) id else null
        }

    /** Remembers which profile this device listens as on [serverUrl] (NER-326). */
    suspend fun saveActiveProfile(serverUrl: String, id: Long) {
        context.dataStore.edit { prefs ->
            prefs[KEY_ACTIVE_PROFILE_SERVER] = serverUrl.trimEnd('/')
            prefs[KEY_ACTIVE_PROFILE_ID] = id
        }
    }

    /** Drops only the API key (server URL stays) — used when the server rejects it. */
    suspend fun clearApiKey() {
        context.dataStore.edit { it.remove(KEY_API_KEY) }
    }

    suspend fun setPlayerBarTapOpensPlayer(value: Boolean) {
        context.dataStore.edit { it[KEY_PLAYERBAR_TAP_OPENS_PLAYER] = value }
    }

    suspend fun setAlbumViewStyle(style: String) {
        context.dataStore.edit { it[KEY_ALBUM_VIEW_STYLE] = style }
    }

    suspend fun setPlaylistViewStyle(style: String) {
        context.dataStore.edit { it[KEY_PLAYLIST_VIEW_STYLE] = style }
    }

    suspend fun setSortAscending(ascending: Boolean) {
        context.dataStore.edit { it[KEY_SORT_ASCENDING] = ascending }
    }

    suspend fun setPlaylistSort(sort: String) {
        context.dataStore.edit { prefs -> prefs[KEY_PLAYLIST_SORT] = sort }
    }

    suspend fun setMaterialYou(enabled: Boolean) {
        context.dataStore.edit { it[KEY_MATERIAL_YOU] = enabled }
    }

    suspend fun setMaterialYouOverride(enabled: Boolean) {
        context.dataStore.edit { it[KEY_MATERIAL_YOU_OVERRIDE] = enabled }
    }

    suspend fun setDeviceName(name: String) {
        // The field is required: a blank entry falls back to the model name
        // rather than recording plays against an unnamed device.
        context.dataStore.edit { prefs ->
            prefs[KEY_DEVICE_NAME] = name.trim().ifBlank { Build.MODEL }
        }
    }

    suspend fun setOfflineMode(enabled: Boolean) {
        context.dataStore.edit { prefs -> prefs[KEY_OFFLINE_MODE] = enabled }
    }

    suspend fun setOnlineLyricsEnabled(enabled: Boolean) {
        context.dataStore.edit { prefs -> prefs[KEY_ONLINE_LYRICS_ENABLED] = enabled }
    }

    suspend fun setDownloadMobileData(enabled: Boolean) {
        context.dataStore.edit { prefs -> prefs[KEY_DOWNLOAD_MOBILE_DATA] = enabled }
    }

    suspend fun setSleepTimerEnabled(enabled: Boolean) {
        context.dataStore.edit { prefs -> prefs[KEY_SLEEP_TIMER_ENABLED] = enabled }
    }

    suspend fun setReduceMotion(enabled: Boolean) {
        context.dataStore.edit { prefs -> prefs[KEY_REDUCE_MOTION] = enabled }
    }

    suspend fun setOpenOnLastTab(enabled: Boolean) {
        context.dataStore.edit { prefs -> prefs[KEY_OPEN_ON_LAST_TAB] = enabled }
    }

    suspend fun setAutoCacheEnabled(enabled: Boolean) {
        context.dataStore.edit { prefs -> prefs[KEY_AUTO_CACHE_ENABLED] = enabled }
    }

    suspend fun setAutoCacheMaxBytes(bytes: Long) {
        context.dataStore.edit { prefs -> prefs[KEY_AUTO_CACHE_MAX_BYTES] = bytes }
    }

    suspend fun setBackupBeforeWrite(enabled: Boolean) {
        context.dataStore.edit { prefs -> prefs[KEY_BACKUP_BEFORE_WRITE] = enabled }
    }

    suspend fun setApplyFromPath(enabled: Boolean) {
        context.dataStore.edit { prefs -> prefs[KEY_APPLY_FROM_PATH] = enabled }
    }

    suspend fun setLastTab(route: String) {
        context.dataStore.edit { prefs -> prefs[KEY_LAST_TAB] = route }
    }

    /**
     * Home shelf ids in display order; ids from [HOME_SECTION_IDS] that are
     * absent from the list are hidden. Unset means the default order.
     */
    val homeSections: Flow<List<String>> = context.dataStore.data
        .map { prefs ->
            prefs[KEY_HOME_SECTIONS]
                ?.split(',')
                ?.filter { it in HOME_SECTION_IDS }
                ?.ifEmpty { HOME_SECTION_IDS }
                ?: HOME_SECTION_IDS
        }

    suspend fun setHomeSections(sections: List<String>) {
        context.dataStore.edit { prefs -> prefs[KEY_HOME_SECTIONS] = sections.joinToString(",") }
    }

    suspend fun clearCredentials() {
        context.dataStore.edit { prefs ->
            prefs.remove(KEY_SERVER_URL)
            prefs.remove(KEY_API_KEY)
        }
    }
}
