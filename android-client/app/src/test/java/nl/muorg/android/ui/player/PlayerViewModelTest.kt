package nl.muorg.android.ui.player

import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.every
import io.mockk.mockk
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runTest
import nl.muorg.android.MainDispatcherRule
import nl.muorg.android.cast.CastManager
import nl.muorg.android.cast.CastPlaybackState
import nl.muorg.android.data.api.CatalogTrack
import nl.muorg.android.data.api.Playlist
import nl.muorg.android.data.api.schema.TrackLyrics
import nl.muorg.android.data.preferences.AppPreferences
import nl.muorg.android.data.repository.AddConflictCheck
import nl.muorg.android.data.repository.ExternalLyricsRepository
import nl.muorg.android.data.repository.ExternalLyricsResult
import nl.muorg.android.data.repository.LyricsSource
import nl.muorg.android.data.repository.LibraryRepository
import nl.muorg.android.data.repository.LocalLibraryRepository
import nl.muorg.android.data.repository.NetworkStatus
import nl.muorg.android.data.repository.OfflineDownloadManager
import nl.muorg.android.data.repository.PlaylistRepository
import nl.muorg.android.player.PlayerController
import nl.muorg.android.player.PlayerState
import nl.muorg.android.ui.UiMessenger
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test

/**
 * The favorite toggle in server mode.
 *
 * The regression this exists for: pressing Favorite on a track whose heart was
 * empty toasted "Already in favorites". The local favorites set — what the
 * heart renders — is never synced from the server's Favorites playlist, so
 * when the server playlist is ahead (a track favorited on another device or
 * the web client), the toggle takes the "add" branch and the defensive
 * duplicate check reports the track as already present.
 */
class PlayerViewModelTest {

    @get:Rule
    val mainDispatcher = MainDispatcherRule()

    private fun track(id: Int) = CatalogTrack(
        id = id,
        path = "/m/$id.mp3",
        rootId = 1,
        format = "mp3",
        mtimeSecs = 0,
        hasCover = false,
        playCount = 0,
    )

    private val favoritesPlaylist = Playlist(id = 1, name = "Favorites", icon = "⭐", trackCount = 1)

    private class Fixture(
        val viewModel: PlayerViewModel,
        val uiMessenger: UiMessenger,
        val toasts: MutableList<String>,
        val hydratedFavorites: MutableList<Set<String>>,
        val playerState: MutableStateFlow<PlayerState>,
        val libraryRepository: LibraryRepository,
        val externalLyricsRepository: ExternalLyricsRepository,
        val onlineLyricsEnabled: MutableStateFlow<Boolean>,
        val offlineMode: MutableStateFlow<Boolean>,
        val networkOnline: MutableStateFlow<Boolean>,
    )

    private fun fixture(
        serverFavorites: List<Int>,
        localFavorites: Set<String>,
        onlineLyricsEnabled: Boolean = false,
        offlineMode: Boolean = false,
        networkOnline: Boolean = true,
    ): Fixture {
        val playerState = MutableStateFlow(PlayerState(favorites = localFavorites))
        val playerController = mockk<PlayerController>()
        every { playerController.state } returns playerState
        every { playerController.toggleFavorite(any()) } answers {
            val t = firstArg<CatalogTrack>()
            val id = t.id.toString()
            val current = playerState.value.favorites
            playerState.value = playerState.value.copy(
                favorites = if (id in current) current - id else current + id,
            )
        }

        val playlistRepository = mockk<PlaylistRepository>()
        coEvery { playlistRepository.getPlaylists() } returns Result.success(listOf(favoritesPlaylist))
        coEvery { playlistRepository.getTracksFor(any()) } returns Result.success(serverFavorites)
        coEvery { playlistRepository.checkAddConflict(any(), any()) } answers {
            val tracks = secondArg<List<CatalogTrack>>()
            val newTracks = tracks.filter { it.id !in serverFavorites }
            AddConflictCheck(newTracks = newTracks, alreadyPresentCount = tracks.size - newTracks.size)
        }
        coEvery { playlistRepository.addTracks(any<Playlist>(), any()) } returns Result.success(Unit)
        coEvery { playlistRepository.addTracks(any<Int>(), any()) } returns Result.success(Unit)
        coEvery { playlistRepository.removeTracks(any(), any()) } returns Result.success(Unit)

        val hydratedFavorites = mutableListOf<Set<String>>()
        val onlineLyrics = MutableStateFlow(onlineLyricsEnabled)
        val offline = MutableStateFlow(offlineMode)
        val network = MutableStateFlow(networkOnline)
        val preferences = mockk<AppPreferences>()
        every { preferences.musicMode } returns flowOf("remote")
        every { preferences.onlineLyricsEnabled } returns onlineLyrics
        every { preferences.offlineMode } returns offline
        every { preferences.sleepTimerEnabled } returns flowOf(false)
        coEvery { preferences.setFavorites(any()) } answers {
            hydratedFavorites.add(firstArg())
            Unit
        }

        val castManager = mockk<CastManager>()
        every { castManager.isCasting } returns MutableStateFlow(false)
        every { castManager.castDeviceName } returns MutableStateFlow(null)
        every { castManager.castVolume } returns MutableStateFlow(null)
        every { castManager.castPlaybackState } returns MutableStateFlow(CastPlaybackState())
        every { castManager.trackFinished } returns MutableSharedFlow<Unit>()

        val toasts = mutableListOf<String>()
        val uiMessenger = UiMessenger()
        val libraryRepository = mockk<LibraryRepository>(relaxed = true)
        val externalLyricsRepository = mockk<ExternalLyricsRepository>(relaxed = true)
        coEvery { externalLyricsRepository.resolveExternal(any(), any(), any()) } returns null
        val networkStatus = mockk<NetworkStatus>()
        every { networkStatus.online } returns network
        val viewModel = PlayerViewModel(
            playerController,
            playlistRepository,
            mockk<LocalLibraryRepository>(relaxed = true),
            preferences,
            castManager,
            libraryRepository,
            externalLyricsRepository,
            networkStatus,
            mockk<OfflineDownloadManager>(relaxed = true),
            uiMessenger,
        )
        return Fixture(
            viewModel,
            uiMessenger,
            toasts,
            hydratedFavorites,
            playerState,
            libraryRepository,
            externalLyricsRepository,
            onlineLyrics,
            offline,
            network,
        )
    }

    @Test
    fun `favoriting a track already in the server playlist shows no toast`() = runTest {
        // The desync: the track is in the server's Favorites playlist (added
        // on another device) but the local favorites set — what the heart
        // shows — does not have it, so the heart was empty when pressed.
        val f = fixture(serverFavorites = listOf(1), localFavorites = emptySet())
        val collector = launch { f.uiMessenger.messages.collect { f.toasts.add(it.text) } }
        advanceUntilIdle()

        f.viewModel.toggleFavorite(track(1))
        advanceUntilIdle()
        collector.cancelAndJoin()

        assertEquals(emptyList<String>(), f.toasts)
    }

    @Test
    fun `favoriting a new track adds it without a toast`() = runTest {
        val f = fixture(serverFavorites = emptyList(), localFavorites = emptySet())
        val collector = launch { f.uiMessenger.messages.collect { f.toasts.add(it.text) } }
        advanceUntilIdle()

        f.viewModel.toggleFavorite(track(1))
        advanceUntilIdle()
        collector.cancelAndJoin()

        assertEquals(emptyList<String>(), f.toasts)
    }

    @Test
    fun `the local favorites set hydrates from the server playlist`() = runTest {
        val f = fixture(serverFavorites = listOf(1, 2), localFavorites = emptySet())
        advanceUntilIdle()

        assertEquals(setOf("1", "2"), f.hydratedFavorites.lastOrNull())
    }

    @Test
    fun `lyrics load for the current server track`() = runTest {
        val f = fixture(serverFavorites = emptyList(), localFavorites = emptySet())
        val expected = TrackLyrics(
            lyrics = "[00:01]Hello",
            syncFormat = "lrc",
            trackId = 1,
        )
        coEvery { f.libraryRepository.getTrackLyrics(1) } returns Result.success(expected)

        f.playerState.value = PlayerState(currentTrack = track(1))
        advanceUntilIdle()

        assertEquals(expected, f.viewModel.lyrics.value)
    }

    @Test
    fun `embedded lyrics take precedence over enabled online providers`() = runTest {
        val f = fixture(
            serverFavorites = emptyList(),
            localFavorites = emptySet(),
            onlineLyricsEnabled = true,
        )
        val expected = TrackLyrics("embedded", "plain", 1)
        coEvery { f.libraryRepository.getTrackLyrics(1) } returns Result.success(expected)

        f.playerState.value = PlayerState(currentTrack = track(1))
        advanceUntilIdle()

        assertEquals(expected, f.viewModel.lyrics.value)
        assertEquals(LyricsSource.EMBEDDED, f.viewModel.lyricsSource.value)
        coVerify(exactly = 0) { f.externalLyricsRepository.resolveExternal(any(), any(), any()) }
    }

    @Test
    fun `enabling online lyrics loads and labels a provider result`() = runTest {
        val f = fixture(serverFavorites = emptyList(), localFavorites = emptySet())
        coEvery { f.libraryRepository.getTrackLyrics(1) } returns Result.success(null)
        val expected = ExternalLyricsResult(
            lyrics = TrackLyrics("provider words", "plain", 1),
            source = LyricsSource.LRCLIB,
        )
        coEvery { f.externalLyricsRepository.resolveExternal(any(), true, true) } returns expected

        f.playerState.value = PlayerState(currentTrack = track(1))
        advanceUntilIdle()
        assertNull(f.viewModel.lyrics.value)

        f.onlineLyricsEnabled.value = true
        advanceUntilIdle()

        assertEquals(expected.lyrics, f.viewModel.lyrics.value)
        assertEquals(LyricsSource.LRCLIB, f.viewModel.lyricsSource.value)
    }

    @Test
    fun `offline mode skips embedded lookup and allows only cached provider results`() = runTest {
        val f = fixture(
            serverFavorites = emptyList(),
            localFavorites = emptySet(),
            onlineLyricsEnabled = true,
            offlineMode = true,
        )
        val cached = ExternalLyricsResult(
            lyrics = TrackLyrics("cached words", "plain", 1),
            source = LyricsSource.LRCLIB,
        )
        coEvery { f.externalLyricsRepository.resolveExternal(any(), true, false) } returns cached

        f.playerState.value = PlayerState(currentTrack = track(1))
        advanceUntilIdle()

        coVerify(exactly = 0) { f.libraryRepository.getTrackLyrics(any()) }
        assertEquals(cached.lyrics, f.viewModel.lyrics.value)
    }

    @Test
    fun `disabled online lyrics do not invoke the provider repository`() = runTest {
        val f = fixture(serverFavorites = emptyList(), localFavorites = emptySet())
        coEvery { f.libraryRepository.getTrackLyrics(1) } returns Result.success(null)

        f.playerState.value = PlayerState(currentTrack = track(1))
        advanceUntilIdle()

        coVerify(exactly = 0) { f.externalLyricsRepository.resolveExternal(any(), any(), any()) }
        assertNull(f.viewModel.lyrics.value)
    }

    @Test
    fun `local tracks do not request server lyrics`() = runTest {
        val f = fixture(serverFavorites = emptyList(), localFavorites = emptySet())

        f.playerState.value = PlayerState(currentTrack = track(1).copy(id = -1))
        advanceUntilIdle()

        coVerify(exactly = 0) { f.libraryRepository.getTrackLyrics(any()) }
        assertNull(f.viewModel.lyrics.value)
    }
}
