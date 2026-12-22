package nl.muorg.android.ui.player

import nl.muorg.android.ui.OrcMood
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import nl.muorg.android.cast.CastManager
import nl.muorg.android.data.api.CatalogTrack
import nl.muorg.android.data.api.MetadataUpdateRequest
import nl.muorg.android.data.api.Playlist
import nl.muorg.android.data.api.schema.TrackLyrics
import nl.muorg.android.data.preferences.AppPreferences
import nl.muorg.android.data.repository.ExternalLyricsRepository
import nl.muorg.android.data.repository.LibraryRepository
import nl.muorg.android.data.repository.LocalLibraryRepository
import nl.muorg.android.data.repository.LyricsSource
import nl.muorg.android.data.repository.NetworkStatus
import nl.muorg.android.data.repository.OfflineDownloadManager
import nl.muorg.android.data.repository.PlaylistRepository
import nl.muorg.android.player.PlayerController
import nl.muorg.android.player.QueueOrigin
import nl.muorg.android.player.PlayerState
import nl.muorg.android.ui.UiMessenger
import nl.muorg.android.ui.friendlyMessage
import nl.muorg.android.ui.icon.PlaylistIconDefaults
import javax.inject.Inject

@HiltViewModel
class PlayerViewModel @Inject constructor(
    private val playerController: PlayerController,
    private val playlistRepository: PlaylistRepository,
    private val localRepository: LocalLibraryRepository,
    private val preferences: AppPreferences,
    private val castManager: CastManager,
    private val libraryRepository: LibraryRepository,
    private val externalLyricsRepository: ExternalLyricsRepository,
    private val networkStatus: NetworkStatus,
    private val offlineDownloadManager: OfflineDownloadManager,
    private val uiMessenger: UiMessenger,
) : ViewModel() {

    // Shuffle-all mode: pool of all available tracks to draw random batches from.
    // Empty means shuffle-all is not active.
    private var shuffleAllPool: List<CatalogTrack> = emptyList()
    // Guard: only refill when queue.size reaches this threshold, preventing double-fires.
    private var shuffleAllMinQueueSize = Int.MAX_VALUE

    /** Ids of tracks fully on disk — drives the track sheet's download toggle. */
    val downloadedTrackIds: StateFlow<Set<Int>> = offlineDownloadManager.observeDownloadedTrackIds()
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptySet())

    val isCasting: StateFlow<Boolean> = castManager.isCasting
    val castDeviceName: StateFlow<String?> = castManager.castDeviceName
    val castVolume: StateFlow<Float?> = castManager.castVolume

    private var sleepTimerJob: Job? = null
    private val _sleepTimerRemainingMs = MutableStateFlow(0L)
    val sleepTimerRemainingMs: StateFlow<Long> = _sleepTimerRemainingMs.asStateFlow()
    /** Feature switch from settings (default off): hides the sleep timer in
     *  the maximized player and the queue. */
    val sleepTimerEnabled: StateFlow<Boolean> = preferences.sleepTimerEnabled.stateIn(
        scope = viewModelScope,
        started = SharingStarted.WhileSubscribed(5_000),
        initialValue = false,
    )

    val sleepTimerActive: StateFlow<Boolean> = _sleepTimerRemainingMs
        .map { it > 0L }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), false)

    fun buildCastRouteSelector() = castManager.buildRouteSelector()
    fun setCastVolume(value: Float) = castManager.setCastVolume(value)

    // When casting, mirror the Chromecast's playback state; otherwise use local ExoPlayer state.
    val playerState: StateFlow<PlayerState> = combine(
        playerController.state,
        castManager.isCasting,
        castManager.castPlaybackState,
    ) { local, casting, cast ->
        if (casting) local.copy(
            isPlaying = cast.isPlaying,
            progress = cast.progress,
            positionMs = cast.positionMs,
            durationMs = cast.durationMs.takeIf { it > 0 } ?: local.durationMs,
        ) else local
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), PlayerState())

    private val _playlists = MutableStateFlow<List<Playlist>>(emptyList())
    val playlists: StateFlow<List<Playlist>> = _playlists.asStateFlow()

    private val _currentTrackMembership = MutableStateFlow<Set<Int>>(emptySet())
    val currentTrackMembership: StateFlow<Set<Int>> = _currentTrackMembership.asStateFlow()

    private val _lyrics = MutableStateFlow<TrackLyrics?>(null)
    val lyrics: StateFlow<TrackLyrics?> = _lyrics.asStateFlow()
    private val _lyricsSource = MutableStateFlow<LyricsSource?>(null)
    val lyricsSource: StateFlow<LyricsSource?> = _lyricsSource.asStateFlow()
    private var lyricsJob: Job? = null

    private data class LyricsRequest(
        val track: CatalogTrack?,
        val enabled: Boolean,
        val online: Boolean,
        val offline: Boolean,
    )

    /**
     * Surface a message on the app-wide Snackbar channel.
     *
     * Every screen that shows a track sheet already wires its `onToast` to
     * this, so actions inside the sheet report through here rather than
     * each call site growing its own callback.
     */
    fun showToast(message: String) = uiMessenger.show(message)

    init {
        viewModelScope.launch {
            ensureFavoritesPlaylist()
            refreshPlaylists()
        }
        // When cast session starts, pause local player and load track onto the Chromecast
        viewModelScope.launch {
            castManager.isCasting.drop(1).collect { casting ->
                if (casting) {
                    val track = playerController.state.value.currentTrack ?: return@collect
                    if (playerController.state.value.isPlaying) playerController.playPause()
                    castCurrentTrack(track)
                }
            }
        }
        // When cast finishes a track, advance the local queue and cast the next track
        viewModelScope.launch {
            castManager.trackFinished.collect {
                val prevId = playerController.state.value.currentTrack?.id
                playerController.skipNext()
                // Wait for PlayerController to confirm the new track before casting it
                val next = playerController.state
                    .first { it.currentTrack != null && it.currentTrack.id != prevId }
                    .currentTrack ?: return@collect
                castCurrentTrack(next)
            }
        }
        // Watchdog: if casting is active and local player is somehow still playing, pause it
        viewModelScope.launch {
            combine(
                castManager.isCasting,
                playerController.state.map { it.isPlaying }.distinctUntilChanged(),
            ) { casting, localPlaying -> casting && localPlaying }
                .distinctUntilChanged()
                .collect { bothPlaying ->
                    if (bothPlaying) playerController.playPause()
                }
        }
        // Lyrics are track-scoped. Cancel the previous request as soon as the
        // track, setting, offline mode, or connectivity changes so a slow
        // response cannot show stale words or make an offline external request.
        viewModelScope.launch {
            combine(
                playerController.state.map { it.currentTrack },
                preferences.onlineLyricsEnabled,
                preferences.offlineMode,
                networkStatus.online,
            ) { track, enabled, offline, online ->
                LyricsRequest(track, enabled, online && !offline, offline)
            }
                .distinctUntilChanged()
                .collect { request ->
                    loadLyrics(request.track, request.enabled, request.online, request.offline)
                }
        }
        // Auto-refill shuffle-all queue: when ≤1 track remains after the current one, append 20 more.
        viewModelScope.launch {
            playerController.state.collect { state ->
                if (shuffleAllPool.isEmpty()) return@collect
                val queue = state.queue
                val currentTrack = state.currentTrack ?: return@collect
                val currentIndex = queue.indexOfFirst { it.id == currentTrack.id }
                if (currentIndex < 0) return@collect
                val remaining = queue.size - 1 - currentIndex
                if (remaining <= 1 && queue.size >= shuffleAllMinQueueSize) {
                    shuffleAllMinQueueSize = queue.size + 1
                    // Topping up shuffle-all extends the context, so it lands
                    // behind anything the listener queued rather than ahead.
                    playerController.appendToContext(shuffleAllPool.shuffled().take(20))
                }
            }
        }
    }

    private fun loadLyrics(track: CatalogTrack?, enabled: Boolean, online: Boolean, offline: Boolean) {
        lyricsJob?.cancel()
        _lyrics.value = null
        _lyricsSource.value = null
        if (track == null) return

        val requestedTrack = track.id to track.path
        lyricsJob = viewModelScope.launch {
            // Local-library tracks have no server lyrics row, but their
            // metadata can still use an enabled online provider lookup.
            val embedded = if (offline || preferences.musicMode.first() == "local" || track.id <= 0) {
                null
            } else {
                libraryRepository.getTrackLyrics(track.id).getOrNull()
            }
            val current = playerController.state.value.currentTrack
            if (!embedded?.lyrics.isNullOrBlank()) {
                if (current?.let { it.id to it.path } == requestedTrack) {
                    _lyrics.value = embedded
                    _lyricsSource.value = LyricsSource.EMBEDDED
                }
                return@launch
            }

            val result = if (enabled) {
                externalLyricsRepository.resolveExternal(track, true, online)
            } else {
                null
            }
            val currentAfterFetch = playerController.state.value.currentTrack
            if (currentAfterFetch?.let { it.id to it.path } == requestedTrack) {
                _lyrics.value = result?.lyrics
                _lyricsSource.value = result?.source
            }
        }
    }

    fun loadCurrentTrackMembership(track: CatalogTrack) {
        viewModelScope.launch {
            val mode = preferences.musicMode.first()
            if (mode == "local") {
                val membership = localRepository.getPlaylistMembershipByPath()
                _currentTrackMembership.value = membership[track.path] ?: emptySet()
            } else {
                _currentTrackMembership.value = emptySet()
            }
        }
    }

    fun addTrackToPlaylist(track: CatalogTrack, playlistId: Int) {
        viewModelScope.launch {
            val mode = preferences.musicMode.first()
            if (mode == "local") {
                localRepository.addTracksToPlaylist(playlistId, listOf(track))
                refreshPlaylists()
                loadCurrentTrackMembership(track)
            } else {
                // The picker's playlists are already loaded, so pass the
                // playlist itself and save the repository a lookup.
                val playlist = _playlists.value.find { it.id == playlistId }
                if (playlist == null) {
                    uiMessenger.show("Playlist not found")
                    return@launch
                }
                // The server's add_tracks uses a plain INSERT with no
                // uniqueness constraint, so check for duplicates first.
                val check = playlistRepository.checkAddConflict(playlist, listOf(track))
                if (check.alreadyPresentCount > 0) {
                    uiMessenger.show("Already in this playlist")
                    return@launch
                }
                playlistRepository.addTracks(playlist, listOf(track.id))
                    .onFailure { uiMessenger.showError(it) }
            }
        }
    }

    /**
     * Add several tracks (an album's, from a card's menu) to a playlist,
     * skipping the ones it already holds.
     */
    fun addTracksToPlaylist(tracks: List<CatalogTrack>, playlistId: Int) {
        if (tracks.isEmpty()) return
        viewModelScope.launch {
            val mode = preferences.musicMode.first()
            if (mode == "local") {
                localRepository.addTracksToPlaylist(playlistId, tracks)
                refreshPlaylists()
                return@launch
            }
            val playlist = _playlists.value.find { it.id == playlistId }
            if (playlist == null) {
                uiMessenger.show("Playlist not found")
                return@launch
            }
            val check = playlistRepository.checkAddConflict(playlist, tracks)
            if (check.newTracks.isEmpty()) {
                uiMessenger.show("All tracks already in this playlist")
                return@launch
            }
            playlistRepository.addTracks(playlist, check.newTracks.map { it.id })
                .onSuccess {
                    val n = check.newTracks.size
                    uiMessenger.show("Added $n track${if (n == 1) "" else "s"} to ${playlist.name}")
                }
                .onFailure { uiMessenger.showError(it) }
        }
    }

    fun removeTrackFromPlaylist(track: CatalogTrack, playlistId: Int) {
        viewModelScope.launch {
            val mode = preferences.musicMode.first()
            if (mode == "local") {
                localRepository.removeTrackFromPlaylist(playlistId, track.path)
                refreshPlaylists()
                loadCurrentTrackMembership(track)
            } else {
                playlistRepository.removeTracks(playlistId, listOf(track.id))
            }
        }
    }

    fun createPlaylist(name: String) {
        viewModelScope.launch {
            val mode = preferences.musicMode.first()
            if (mode == "local") {
                runCatching { localRepository.createPlaylist(name) }
                refreshPlaylists()
            } else {
                playlistRepository.createPlaylist(name, PlaylistIconDefaults.VALUE)
                    .onFailure { uiMessenger.showError(it) }
                refreshPlaylists()
            }
        }
    }

    private suspend fun refreshPlaylists() {
        val mode = preferences.musicMode.first()
        if (mode == "local") {
            _playlists.value = localRepository.getPlaylists()
        } else {
            playlistRepository.getPlaylists().onSuccess { playlists ->
                _playlists.value = playlists
                hydrateFavorites(playlists)
            }
        }
    }

    // Seed the local favorites set from the server's Favorites playlist so the
    // heart icons match what the server holds (e.g. favorited on another device).
    // Only writes on success — a failed read must not wipe the hearts.
    private suspend fun hydrateFavorites(playlists: List<Playlist>) {
        val favorites = playlists.firstOrNull { it.name == FAVORITES_PLAYLIST_NAME } ?: return
        playlistRepository.getTracksFor(favorites).onSuccess { ids ->
            preferences.setFavorites(ids.map { it.toString() }.toSet())
        }
    }

    fun playTrack(track: CatalogTrack, queue: List<CatalogTrack>) {
        shuffleAllPool = emptyList()
        shuffleAllMinQueueSize = Int.MAX_VALUE
        viewModelScope.launch {
            playerController.updateTrackCache(queue)
            playerController.playTrack(track, queue)
            offlineDownloadManager.maybeAutoCache(track)
            if (castManager.isCasting.value) castCurrentTrack(track)
        }
    }

    fun startShuffleAll(allTracks: List<CatalogTrack>) {
        if (allTracks.isEmpty()) return
        shuffleAllPool = allTracks
        shuffleAllMinQueueSize = 0
        val firstBatch = allTracks.shuffled().take(20)
        playerController.disableShuffle()
        viewModelScope.launch {
            playerController.updateTrackCache(firstBatch)
            playerController.playTrack(firstBatch.first(), firstBatch)
        }
    }

    private suspend fun castCurrentTrack(track: CatalogTrack) {
        val baseUrl = preferences.serverUrl.first()
        if (track.localFilePath != null) {
            // Local file — no stream token needed; LocalCastServer serves it over WiFi
            castManager.castTrack(track, baseUrl, "")
        } else {
            libraryRepository.getStreamTokenInfo(track.id).onSuccess { info ->
                castManager.castTrack(track, baseUrl, info.token, serverFlac = info.flac, serverWav = info.wav)
            }
        }
    }

    fun playPause() {
        if (castManager.isCasting.value) castManager.remotePlayPause() else playerController.playPause()
    }

    fun seekTo(fraction: Float) {
        if (castManager.isCasting.value) castManager.remoteSeek(fraction) else playerController.seekTo(fraction)
    }

    fun skipNext() {
        playerController.skipNext()
        if (castManager.isCasting.value) {
            viewModelScope.launch {
                val track = playerController.state.value.currentTrack ?: return@launch
                castCurrentTrack(track)
            }
        }
    }

    fun skipPrevious() {
        playerController.skipPrevious()
        if (castManager.isCasting.value) {
            viewModelScope.launch {
                val track = playerController.state.value.currentTrack ?: return@launch
                castCurrentTrack(track)
            }
        }
    }

    fun toggleShuffle() {
        playerController.toggleShuffle()
    }

    fun enableShuffle() {
        playerController.enableShuffle()
    }

    fun disableShuffle() {
        playerController.disableShuffle()
    }

    fun cycleRepeatMode() {
        playerController.cycleRepeatMode()
    }

    fun skipTo(track: CatalogTrack) {
        playerController.skipTo(track)
        if (castManager.isCasting.value) {
            viewModelScope.launch { castCurrentTrack(track) }
        }
    }

    fun startSleepTimer(durationMs: Long) {
        sleepTimerJob?.cancel()
        _sleepTimerRemainingMs.value = durationMs
        sleepTimerJob = viewModelScope.launch {
            while (_sleepTimerRemainingMs.value > 0L) {
                delay(1000)
                _sleepTimerRemainingMs.value = (_sleepTimerRemainingMs.value - 1000L).coerceAtLeast(0L)
            }
            if (castManager.isCasting.value) {
                if (castManager.castPlaybackState.value.isPlaying) castManager.remotePlayPause()
            } else {
                if (playerController.state.value.isPlaying) playerController.playPause()
            }
        }
    }

    fun cancelSleepTimer() {
        sleepTimerJob?.cancel()
        sleepTimerJob = null
        _sleepTimerRemainingMs.value = 0L
    }

    fun removeFromQueue(track: CatalogTrack) {
        playerController.removeFromQueue(track)
        // The track returns to the end of the user queue on Undo, not its
        // original index — PlaybackQueue has no insert-at-index.
        uiMessenger.showWithAction("Removed from queue", "Undo") {
            playerController.addTracksToQueue(listOf(track))
        }
    }

    /** Clear-all keeps its one-tap button — nothing stored is destroyed — but offers Undo. */
    fun clearQueueWithUndo() {
        val snapshot = playerState.value.playbackQueue.upNext.map { it.track }
        playerController.clearQueue()
        if (snapshot.isNotEmpty()) {
            uiMessenger.showWithAction("Queue cleared", "Undo") {
                playerController.addTracksToQueue(snapshot)
            }
        }
    }
    fun clearUserQueue() = playerController.clearUserQueue()
    fun reorderQueue(fromIndex: Int, toIndex: Int, intoSection: QueueOrigin? = null) =
        playerController.reorderQueue(fromIndex, toIndex, intoSection)
    fun addToQueue(track: CatalogTrack) {
        playerController.addToQueue(track)
        uiMessenger.show("Added to queue", OrcMood.Happy)
    }
    fun addTracksToQueue(tracks: List<CatalogTrack>) {
        if (tracks.isEmpty()) return
        playerController.addTracksToQueue(tracks)
        uiMessenger.show("Added to queue", OrcMood.Happy)
    }
    fun playNext(track: CatalogTrack) {
        playerController.playNext(track)
        uiMessenger.show("Will play next", OrcMood.Happy)
    }

    /** Set or clear the 1–5 star rating; tapping the current star clears it. */
    fun setRating(track: CatalogTrack, rating: Int?) {
        viewModelScope.launch {
            libraryRepository.setRating(track.id, rating).fold(
                onSuccess = { uiMessenger.show(if (rating == null) "Rating cleared" else "Rated $rating/5") },
                onFailure = { e -> uiMessenger.show("Failed to rate: ${e.friendlyMessage()}", OrcMood.Worried) },
            )
        }
    }

    /** Permanently delete the track's file and catalog row (server mode only). */
    fun deleteTrack(track: CatalogTrack) {
        viewModelScope.launch {
            libraryRepository.deleteTrack(track.id).fold(
                onSuccess = { uiMessenger.show("Deleted", OrcMood.Happy) },
                onFailure = { e -> uiMessenger.show("Failed to delete: ${e.friendlyMessage()}", OrcMood.Worried) },
            )
        }
    }

    /** Download a single track for offline, or remove its download. */
    fun toggleTrackDownload(track: CatalogTrack, downloaded: Boolean) {
        if (downloaded) {
            offlineDownloadManager.removeTrack(track.id)
            uiMessenger.show("Removed offline download")
        } else {
            offlineDownloadManager.downloadSingleTrack(track)
        }
    }

    /** Start a context and shuffle it — the playlist screen's shuffle button. */
    fun shuffleTracks(tracks: List<CatalogTrack>) {
        if (tracks.isEmpty()) return
        shuffleAllPool = emptyList()
        shuffleAllMinQueueSize = Int.MAX_VALUE
        playerController.enableShuffle()
        playTrack(tracks.random(), tracks)
    }
    fun saveMetadata(
        track: CatalogTrack,
        title: String?,
        artist: String?,
        album: String?,
        albumArtist: String?,
        genre: String?,
        year: Int?,
    ) {
        viewModelScope.launch {
            val mode = preferences.musicMode.first()
            val update = MetadataUpdateRequest(
                title = title?.takeIf { it != track.title && it.isNotBlank() },
                artist = artist?.takeIf { it != track.artist && it.isNotBlank() },
                album = album?.takeIf { it != track.album && it.isNotBlank() },
                albumArtist = albumArtist?.takeIf { it != track.albumArtist && it.isNotBlank() },
                genre = genre?.takeIf { it != track.genre && it.isNotBlank() },
                year = year?.takeIf { it != track.year },
                backupBeforeWrite = preferences.backupBeforeWrite.first(),
            )
            if (!update.hasAnyField()) {
                uiMessenger.show("No changes to save")
                return@launch
            }
            if (mode == "local") {
                runCatching {
                    localRepository.updateTrackMetadata(-track.id, update)
                }.onFailure { e ->
                    uiMessenger.show("Failed to save: ${e.friendlyMessage()}", OrcMood.Worried)
                }
            } else {
                libraryRepository.patchTrackMetadata(track.id, update).onFailure { e ->
                    uiMessenger.show("Failed to save: ${e.friendlyMessage()}", OrcMood.Worried)
                }
            }
        }
    }

    /**
     * Rename a track's file on the server. Pre-flights with [LibraryRepository.checkRename]
     * so a collision is reported before the rename is attempted.
     */
    fun renameTrackFile(track: CatalogTrack, newPath: String) {
        viewModelScope.launch {
            val trimmed = newPath.trim()
            if (trimmed.isBlank() || trimmed == track.path) {
                uiMessenger.show("Enter a new path")
                return@launch
            }
            // Pre-flight: refuse before touching the disk if the destination
            // already exists or another track's row holds it.
            val collisions = libraryRepository.checkRename(track.id, trimmed).getOrNull()
            if (collisions != null && collisions.isNotEmpty()) {
                val reason = collisions.first().reason
                uiMessenger.show(
                    if (reason == "exists") "A file already exists at that path"
                    else "Rename would collide with another track"
                )
                return@launch
            }
            libraryRepository.renameTrackFile(track.id, trimmed).fold(
                onSuccess = { uiMessenger.show("File renamed", OrcMood.Happy) },
                onFailure = { e -> uiMessenger.show("Rename failed: ${e.friendlyMessage()}", OrcMood.Worried) },
            )
        }
    }

    fun toggleFavorite(track: CatalogTrack) {
        viewModelScope.launch {
            val wasFavorite = track.id.toString() in playerController.state.value.favorites
            playerController.toggleFavorite(track)
            val playlistId = ensureFavoritesPlaylist() ?: return@launch
            val mode = preferences.musicMode.first()
            if (wasFavorite) {
                if (mode == "local") localRepository.removeTrackFromPlaylist(playlistId, track.path)
                else playlistRepository.removeTracks(playlistId, listOf(track.id))
            } else {
                if (mode == "local") {
                    localRepository.addTracksToPlaylist(playlistId, listOf(track))
                } else {
                    // Defensive: the local favorites set may be out of sync
                    // with the server playlist (added on another device), so
                    // check before adding to avoid a duplicate row. Success is
                    // silent — the heart already shows it; only failures speak.
                    val playlist = _playlists.value.find { it.id == playlistId }
                    if (playlist != null) {
                        val check = playlistRepository.checkAddConflict(playlist, listOf(track))
                        if (check.alreadyPresentCount > 0) {
                            refreshPlaylists()
                            return@launch
                        }
                        playlistRepository.addTracks(playlist, listOf(track.id))
                            .onFailure { uiMessenger.showError(it) }
                    } else {
                        playlistRepository.addTracks(playlistId, listOf(track.id))
                            .onFailure { uiMessenger.showError(it) }
                    }
                }
            }
            refreshPlaylists()
        }
    }

    private suspend fun ensureFavoritesPlaylist(): Int? {
        val mode = preferences.musicMode.first()
        return if (mode == "local") {
            val existing = localRepository.getPlaylists().firstOrNull { it.name == FAVORITES_PLAYLIST_NAME }
            existing?.id ?: localRepository.createPlaylist(FAVORITES_PLAYLIST_NAME, PlaylistIconDefaults.FAVORITES_VALUE).id
        } else {
            val playlists = playlistRepository.getPlaylists().getOrNull() ?: return null
            val existing = playlists.firstOrNull { it.name == FAVORITES_PLAYLIST_NAME }
            existing?.id ?: playlistRepository.createPlaylist(FAVORITES_PLAYLIST_NAME, PlaylistIconDefaults.FAVORITES_VALUE).getOrNull()?.id
        }
    }

    companion object {
        private const val FAVORITES_PLAYLIST_NAME = "Favorites"
    }
}
