package nl.muorg.android.ui.screen.settings

import nl.muorg.android.ui.easteregg.JanitorEasterEgg
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.PowerManager
import android.provider.Settings
import nl.muorg.android.ui.OrcMood
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import nl.muorg.android.BuildConfig
import nl.muorg.android.data.api.GithubRelease
import nl.muorg.android.data.api.bodyOrThrow
import nl.muorg.android.data.api.schema.MuorgApi
import nl.muorg.android.data.api.toDomain
import nl.muorg.android.data.api.Stats
import nl.muorg.android.data.preferences.AppPreferences
import nl.muorg.android.data.repository.LibraryRepository
import nl.muorg.android.data.repository.OfflineDownloadManager
import nl.muorg.android.data.repository.LocalLibraryRepository
import nl.muorg.android.player.PlayerController
import nl.muorg.android.ui.UiMessenger
import nl.muorg.android.ui.screen.library.SortMode
import java.net.URL
import javax.inject.Inject

enum class RefreshStatus { IDLE, LOADING, SUCCESS, ERROR }

enum class ScanStatus { IDLE, SCANNING, DONE, ERROR }

enum class SourceMode { ONLINE_SERVER, LOCAL_LIBRARY }

data class SettingsUiState(
    val serverUrl: String = "",
    val serverVersion: String? = null,
    val serverUpdateInProgress: Boolean = false,
    val serverUpdateResult: String? = null,
    val showLogoutDialog: Boolean = false,
    val stats: Stats? = null,
    val statsError: Boolean = false,
    val continuousPlayback: Boolean = true,
    val defaultSort: SortMode = SortMode.BY_ALBUM,
    val showSortDropdown: Boolean = false,
    val latestVersion: String? = null,
    val latestReleaseUrl: String? = null,
    val refreshStatus: RefreshStatus = RefreshStatus.IDLE,
    val refreshError: String? = null,
    val musicMode: String = "remote",
    val localFolderUris: Set<String> = emptySet(),
    val scanStatus: ScanStatus = ScanStatus.IDLE,
    val scanTrackCount: Int = 0,
    val scanProgress: Int = 0,
    val scanTotal: Int = 0,
    val sourceMode: SourceMode = SourceMode.ONLINE_SERVER,
    val showSwitchConfirmDialog: Boolean = false,
    val pendingSourceMode: SourceMode? = null,
    val useTrueBlack: Boolean = false,
    val xmasMode: String = "auto",
    val playerBarTapOpensPlayer: Boolean = true,
    val materialYou: Boolean = false,
    val materialYouOverride: Boolean = false,
    val albumViewStyle: String = "grid",
    val sortAscending: Boolean = true,
    val deviceName: String = "",
    val offlineMode: Boolean = false,
    val onlineLyricsEnabled: Boolean = false,
    val downloadMobileData: Boolean = false,
    val isBatteryOptimizationExempt: Boolean = false,
    val updateCheckInProgress: Boolean = false,
    val sleepTimerEnabled: Boolean = false,
    val reduceMotion: Boolean = false,
    val openOnLastTab: Boolean = true,
    val autoCacheEnabled: Boolean = false,
    val autoCacheMaxBytes: Long = 2L * 1024 * 1024 * 1024,
    val backupBeforeWrite: Boolean = false,
    val applyFromPath: Boolean = false,
    val cachedTrackCount: Int = 0,
    val cachedBytes: Long = 0L,
    val downloadedPlaylistNames: String = "",
    val showClearOfflineDialog: Boolean = false,
    val purgeStatus: RefreshStatus = RefreshStatus.IDLE,
)

@HiltViewModel
class SettingsViewModel @Inject constructor(
    private val preferences: AppPreferences,
    private val api: MuorgApi,
    private val localLibraryRepository: LocalLibraryRepository,
    private val playerController: PlayerController,
    private val libraryRepository: LibraryRepository,
    private val offlineDownloadManager: OfflineDownloadManager,
    @ApplicationContext private val context: Context,
    private val uiMessenger: UiMessenger,
    private val janitorEasterEgg: JanitorEasterEgg,
) : ViewModel() {

    private val _uiState = MutableStateFlow(SettingsUiState())
    val uiState: StateFlow<SettingsUiState> = _uiState.asStateFlow()

    val janitorAwake: StateFlow<Boolean> = janitorEasterEgg.awake

    fun onLogoTapped() = janitorEasterEgg.onLogoTapped()

    private val githubJson = Json { ignoreUnknownKeys = true }

    init {
        refreshBatteryOptimizationExemption()
        viewModelScope.launch {
            val url = preferences.serverUrl.first()
            val continuousPlayback = preferences.continuousPlayback.first()
            val sortName = preferences.defaultSort.first()
            val sortMode = SortMode.entries.firstOrNull { it.name == sortName } ?: SortMode.BY_ALBUM
            _uiState.update {
                it.copy(
                    serverUrl = url,
                    continuousPlayback = continuousPlayback,
                    defaultSort = sortMode,
                )
            }
        }
        viewModelScope.launch {
            preferences.musicMode.collect { mode ->
                _uiState.update { it.copy(
                    musicMode = mode,
                    sourceMode = if (mode == "local") SourceMode.LOCAL_LIBRARY else SourceMode.ONLINE_SERVER,
                )}
                if (mode != "local") fetchServerVersion()
            }
        }
        viewModelScope.launch {
            preferences.localFolderUris.collect { uris ->
                _uiState.update { it.copy(localFolderUris = uris) }
            }
        }
        viewModelScope.launch {
            preferences.useTrueBlack.collect { enabled ->
                _uiState.update { it.copy(useTrueBlack = enabled) }
            }
        }
        viewModelScope.launch {
            preferences.xmasMode.collect { mode ->
                _uiState.update { it.copy(xmasMode = mode) }
            }
        }
        viewModelScope.launch {
            preferences.playerBarTapOpensPlayer.collect { value ->
                _uiState.update { it.copy(playerBarTapOpensPlayer = value) }
            }
        }
        viewModelScope.launch {
            preferences.albumViewStyle.collect { style ->
                _uiState.update { it.copy(albumViewStyle = style) }
            }
        }
        viewModelScope.launch {
            preferences.sortAscending.collect { ascending ->
                _uiState.update { it.copy(sortAscending = ascending) }
            }
        }
        viewModelScope.launch {
            preferences.materialYou.collect { enabled ->
                _uiState.update { it.copy(materialYou = enabled) }
            }
        }
        viewModelScope.launch {
            preferences.materialYouOverride.collect { enabled ->
                _uiState.update { it.copy(materialYouOverride = enabled) }
            }
        }
        viewModelScope.launch {
            preferences.deviceName.collect { name ->
                _uiState.update { it.copy(deviceName = name) }
            }
        }
        viewModelScope.launch {
            preferences.offlineMode.collect { enabled ->
                _uiState.update { it.copy(offlineMode = enabled) }
            }
        }
        viewModelScope.launch {
            preferences.onlineLyricsEnabled.collect { enabled ->
                _uiState.update { it.copy(onlineLyricsEnabled = enabled) }
            }
        }
        viewModelScope.launch {
            preferences.downloadMobileData.collect { enabled ->
                _uiState.update { it.copy(downloadMobileData = enabled) }
            }
        }
        viewModelScope.launch {
            preferences.sleepTimerEnabled.collect { enabled ->
                _uiState.update { it.copy(sleepTimerEnabled = enabled) }
            }
        }
        viewModelScope.launch {
            preferences.reduceMotion.collect { enabled ->
                _uiState.update { it.copy(reduceMotion = enabled) }
            }
        }
        viewModelScope.launch {
            preferences.openOnLastTab.collect { enabled ->
                _uiState.update { it.copy(openOnLastTab = enabled) }
            }
        }
        viewModelScope.launch {
            preferences.autoCacheEnabled.collect { enabled ->
                _uiState.update { it.copy(autoCacheEnabled = enabled) }
            }
        }
        viewModelScope.launch {
            preferences.autoCacheMaxBytes.collect { bytes ->
                _uiState.update { it.copy(autoCacheMaxBytes = bytes) }
            }
        }
        viewModelScope.launch {
            preferences.backupBeforeWrite.collect { enabled ->
                _uiState.update { it.copy(backupBeforeWrite = enabled) }
            }
        }
        viewModelScope.launch {
            preferences.applyFromPath.collect { enabled ->
                _uiState.update { it.copy(applyFromPath = enabled) }
            }
        }
        refreshOfflineStats()
        loadStats()
        checkForUpdate()
    }

    fun loadStats() {
        viewModelScope.launch {
            runCatching { api.getStats().bodyOrThrow("GET /api/stats").toDomain() }.fold(
                onSuccess = { stats -> _uiState.update { it.copy(stats = stats, statsError = false) } },
                onFailure = { _uiState.update { it.copy(statsError = true) } },
            )
        }
    }

    /**
     * Reads the server's version from the `X-Muorg-Version` header on
     * `GET /api/health`, so the info section can show whether the server
     * is behind the app. Fails silently — the row just shows "unknown".
     */
    private fun fetchServerVersion() {
        viewModelScope.launch {
            val version = runCatching { api.health() }
                .getOrNull()
                ?.takeIf { it.isSuccessful }
                ?.headers()
                ?.get("x-muorg-version")
            _uiState.update { it.copy(serverVersion = version) }
        }
    }

    /**
     * Asks the server to check for a newer release. The server ships as a
     * Docker image, so it cannot pull its own replacement — the result says
     * whether an update exists and what to run.
     */
    fun updateServer() {
        viewModelScope.launch {
            _uiState.update { it.copy(serverUpdateInProgress = true, serverUpdateResult = null) }
            val result = runCatching { api.adminUpdate() }
                .getOrNull()
                ?.takeIf { it.isSuccessful }
                ?.body()
            _uiState.update {
                val message = when {
                    result == null -> "Could not reach the server"
                    result.status == "up_to_date" -> "Server is up to date (${result.currentVersion})"
                    result.status == "update_available" ->
                        "Server update available: v${result.latestVersion} — ${result.instructions ?: "pull the new image and recreate the container"}"
                    else -> result.instructions ?: "Update check failed"
                }
                it.copy(serverUpdateInProgress = false, serverUpdateResult = message)
            }
        }
    }

    fun checkForUpdate(userInitiated: Boolean = false) {
        viewModelScope.launch {
            // Offline mode makes no network calls — this one bypasses OkHttp,
            // so the interceptor cannot stop it; the check has to be skipped.
            if (preferences.offlineModeState.value) return@launch
            _uiState.update { it.copy(updateCheckInProgress = true) }
            runCatching {
                withContext(Dispatchers.IO) {
                    val text = URL("https://api.github.com/repos/Nergy101/Muorg/releases?per_page=20").readText()
                    githubJson.decodeFromString<List<GithubRelease>>(text)
                }
            }.onSuccess { releases ->
                // The repo mixes full releases (v3.2.4) with Android-only ones
                // (android-v3.3.12), and neither /releases/latest nor the list
                // order puts the newest Android release first — so compare
                // every Android tag and keep the newest version.
                val newest = releases
                    .filter { it.tagName.startsWith("android-v") }
                    .mapNotNull { release ->
                        Regex("""\d+\.\d+\.\d+""").find(release.tagName)?.value
                            ?.let { version -> version to release }
                    }
                    .reduceOrNull { acc, next -> if (isNewer(next.first, acc.first)) next else acc }
                if (newest != null) {
                    val (latest, release) = newest
                    if (isNewer(latest, BuildConfig.VERSION_NAME)) {
                        _uiState.update {
                            it.copy(latestVersion = latest, latestReleaseUrl = release.htmlUrl)
                        }
                    }
                }
            }.onFailure {
                if (userInitiated) uiMessenger.show("Couldn't check for updates")
            }
            _uiState.update { it.copy(updateCheckInProgress = false) }
        }
    }

    fun refreshData() {
        viewModelScope.launch {
            _uiState.update { it.copy(refreshStatus = RefreshStatus.LOADING, refreshError = null) }
            runCatching { api.getStats().bodyOrThrow("GET /api/stats").toDomain() }.fold(
                onSuccess = { stats ->
                    _uiState.update {
                        it.copy(stats = stats, statsError = false, refreshStatus = RefreshStatus.SUCCESS)
                    }
                },
                onFailure = { e ->
                    _uiState.update {
                        it.copy(statsError = true, refreshStatus = RefreshStatus.ERROR, refreshError = e.message)
                    }
                },
            )
        }
    }

    fun setContinuousPlayback(enabled: Boolean) {
        _uiState.update { it.copy(continuousPlayback = enabled) }
        viewModelScope.launch { preferences.setContinuousPlayback(enabled) }
    }

    fun setUseTrueBlack(enabled: Boolean) {
        _uiState.update { it.copy(useTrueBlack = enabled) }
        viewModelScope.launch { preferences.setUseTrueBlack(enabled) }
    }

    fun setXmasMode(mode: String) {
        _uiState.update { it.copy(xmasMode = mode) }
        viewModelScope.launch { preferences.setXmasMode(mode) }
    }

    fun setMaterialYou(enabled: Boolean) {
        _uiState.update { it.copy(materialYou = enabled) }
        viewModelScope.launch { preferences.setMaterialYou(enabled) }
    }

    fun setMaterialYouOverride(enabled: Boolean) {
        _uiState.update { it.copy(materialYouOverride = enabled) }
        viewModelScope.launch { preferences.setMaterialYouOverride(enabled) }
    }

    fun setPlayerBarTapOpensPlayer(value: Boolean) {
        _uiState.update { it.copy(playerBarTapOpensPlayer = value) }
        viewModelScope.launch { preferences.setPlayerBarTapOpensPlayer(value) }
    }

    fun setAlbumViewStyle(style: String) {
        _uiState.update { it.copy(albumViewStyle = style) }
        viewModelScope.launch { preferences.setAlbumViewStyle(style) }
    }

    fun setSortAscending(ascending: Boolean) {
        _uiState.update { it.copy(sortAscending = ascending) }
        viewModelScope.launch { preferences.setSortAscending(ascending) }
    }

    fun setDefaultSort(mode: SortMode) {
        _uiState.update { it.copy(defaultSort = mode, showSortDropdown = false) }
        viewModelScope.launch { preferences.setDefaultSort(mode.name) }
    }

    fun showSortDropdown() = _uiState.update { it.copy(showSortDropdown = true) }
    fun dismissSortDropdown() = _uiState.update { it.copy(showSortDropdown = false) }

    fun showLogoutDialog() = _uiState.update { it.copy(showLogoutDialog = true) }
    fun dismissLogoutDialog() = _uiState.update { it.copy(showLogoutDialog = false) }

    /**
     * Log out: stop playback and drop the cached catalog, so the next
     * account never sees (or hears) the previous one's session.
     */
    fun logout(onDone: () -> Unit) {
        viewModelScope.launch {
            playerController.stopPlayback()
            libraryRepository.clearCache()
            preferences.clearCredentials()
            onDone()
        }
    }

    fun setDeviceName(name: String) {
        _uiState.update { it.copy(deviceName = name) }
        // The field is required: a blank entry falls back to the model name.
        viewModelScope.launch { preferences.setDeviceName(name) }
    }

    fun setOfflineMode(enabled: Boolean) {
        _uiState.update { it.copy(offlineMode = enabled) }
        viewModelScope.launch { preferences.setOfflineMode(enabled) }
    }

    fun setOnlineLyricsEnabled(enabled: Boolean) {
        _uiState.update { it.copy(onlineLyricsEnabled = enabled) }
        viewModelScope.launch { preferences.setOnlineLyricsEnabled(enabled) }
    }

    fun setDownloadMobileData(enabled: Boolean) {
        _uiState.update { it.copy(downloadMobileData = enabled) }
        viewModelScope.launch { preferences.setDownloadMobileData(enabled) }
    }

    fun setMusicMode(mode: String) {
        viewModelScope.launch { preferences.setMusicMode(mode) }
    }

    fun requestSwitchSourceMode(mode: SourceMode) {
        if (mode == _uiState.value.sourceMode) return
        _uiState.update { it.copy(showSwitchConfirmDialog = true, pendingSourceMode = mode) }
    }

    fun dismissSwitchDialog() = _uiState.update { it.copy(showSwitchConfirmDialog = false, pendingSourceMode = null) }

    fun confirmSwitchSourceMode(onNavigateToWelcome: () -> Unit, onSwitchConfigured: () -> Unit = {}) {
        val mode = _uiState.value.pendingSourceMode ?: return
        _uiState.update { it.copy(showSwitchConfirmDialog = false, pendingSourceMode = null) }
        viewModelScope.launch {
            val modeStr = if (mode == SourceMode.LOCAL_LIBRARY) "local" else "remote"
            preferences.setMusicMode(modeStr)
            if (mode == SourceMode.ONLINE_SERVER) {
                val url = preferences.serverUrl.first()
                // Already connected: reset app state and reload from the
                // server via the switching screen. Not connected: full setup.
                if (url.isEmpty()) onNavigateToWelcome() else onSwitchConfigured()
            } else {
                val uris = preferences.localFolderUris.first()
                if (uris.isEmpty()) onNavigateToWelcome() else onSwitchConfigured()
            }
        }
    }

    fun addFolder(uri: String) {
        viewModelScope.launch { preferences.addLocalFolderUri(uri) }
    }

    fun removeFolder(uri: String) {
        viewModelScope.launch {
            localLibraryRepository.removeTracksForFolder(uri)
            preferences.removeLocalFolderUri(uri)
        }
    }

    /**
     * Whether the system lets this app ignore battery optimizations. Some
     * OEMs stop background playback otherwise, so Settings offers the
     * exemption; the state is re-read on resume because it changes outside
     * the app.
     */
    fun refreshBatteryOptimizationExemption() {
        val powerManager = context.getSystemService(Context.POWER_SERVICE) as PowerManager
        _uiState.update {
            it.copy(isBatteryOptimizationExempt =
                powerManager.isIgnoringBatteryOptimizations(context.packageName))
        }
    }

    /** Opens the system dialog that exempts the app from battery optimization. */
    fun requestBatteryOptimizationExemption() {
        val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
            data = Uri.parse("package:${context.packageName}")
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        try {
            context.startActivity(intent)
        } catch (e: ActivityNotFoundException) {
            // Not every OEM implements the direct dialog; the full list always exists.
            context.startActivity(
                Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            )
        }
    }

    fun scanLibrary() {
        viewModelScope.launch {
            _uiState.update { it.copy(scanStatus = ScanStatus.SCANNING, scanProgress = 0, scanTotal = 0) }
            val uris = preferences.localFolderUris.first()
            runCatching {
                localLibraryRepository.scanAndSave(uris) { done, total ->
                    _uiState.update { it.copy(scanProgress = done, scanTotal = total) }
                }
            }.fold(
                onSuccess = { count ->
                    _uiState.update { it.copy(scanStatus = ScanStatus.DONE, scanTrackCount = count) }
                },
                onFailure = {
                    _uiState.update { it.copy(scanStatus = ScanStatus.ERROR) }
                },
            )
        }
    }

    fun setSleepTimerEnabled(enabled: Boolean) {
        _uiState.update { it.copy(sleepTimerEnabled = enabled) }
        viewModelScope.launch { preferences.setSleepTimerEnabled(enabled) }
    }

    fun setReduceMotion(enabled: Boolean) {
        _uiState.update { it.copy(reduceMotion = enabled) }
        viewModelScope.launch { preferences.setReduceMotion(enabled) }
    }

    fun setOpenOnLastTab(enabled: Boolean) {
        _uiState.update { it.copy(openOnLastTab = enabled) }
        viewModelScope.launch { preferences.setOpenOnLastTab(enabled) }
    }

    fun setAutoCacheEnabled(enabled: Boolean) {
        _uiState.update { it.copy(autoCacheEnabled = enabled) }
        viewModelScope.launch { preferences.setAutoCacheEnabled(enabled) }
    }

    fun setAutoCacheMaxBytes(bytes: Long) {
        _uiState.update { it.copy(autoCacheMaxBytes = bytes) }
        viewModelScope.launch { preferences.setAutoCacheMaxBytes(bytes) }
    }

    fun setBackupBeforeWrite(enabled: Boolean) {
        _uiState.update { it.copy(backupBeforeWrite = enabled) }
        viewModelScope.launch { preferences.setBackupBeforeWrite(enabled) }
    }

    fun setApplyFromPath(enabled: Boolean) {
        _uiState.update { it.copy(applyFromPath = enabled) }
        viewModelScope.launch { preferences.setApplyFromPath(enabled) }
    }

    /** Cached-track count, storage used and downloaded-playlist names for the
     *  Offline section. Re-read when the screen opens and after clearing. */
    fun refreshOfflineStats() {
        viewModelScope.launch {
            val count = offlineDownloadManager.cachedTrackCount()
            val bytes = offlineDownloadManager.cachedBytes()
            val names = offlineDownloadManager.getDownloadedPlaylists()
                .joinToString(", ") { it.name }
            _uiState.update {
                it.copy(cachedTrackCount = count, cachedBytes = bytes, downloadedPlaylistNames = names)
            }
        }
    }

    fun requestClearOffline() {
        _uiState.update { it.copy(showClearOfflineDialog = true) }
    }

    fun dismissClearOffline() {
        _uiState.update { it.copy(showClearOfflineDialog = false) }
    }

    fun clearOfflineCache() {
        _uiState.update { it.copy(showClearOfflineDialog = false) }
        viewModelScope.launch {
            offlineDownloadManager.clearAllOffline()
            refreshOfflineStats()
            uiMessenger.show("Offline cache cleared")
        }
    }

    /** POST /api/admin/purge-deleted — drops tracks the library soft-deleted. */
    fun purgeDeletedTracks() {
        viewModelScope.launch {
            _uiState.update { it.copy(purgeStatus = RefreshStatus.LOADING) }
            runCatching { api.purgeDeleted().bodyOrThrow("POST /api/admin/purge-deleted") }.fold(
                onSuccess = {
                    _uiState.update { it.copy(purgeStatus = RefreshStatus.SUCCESS) }
                    uiMessenger.show("Removed tracks purged", OrcMood.Happy)
                },
                onFailure = { _uiState.update { it.copy(purgeStatus = RefreshStatus.ERROR) } },
            )
        }
    }

    private fun isNewer(candidate: String, current: String): Boolean {
        val c = candidate.removePrefix("v").split(".").mapNotNull { it.toIntOrNull() }
        val cur = current.removePrefix("v").split(".").mapNotNull { it.toIntOrNull() }
        for (i in 0 until maxOf(c.size, cur.size)) {
            val a = c.getOrElse(i) { 0 }
            val b = cur.getOrElse(i) { 0 }
            if (a != b) return a > b
        }
        return false
    }
}
