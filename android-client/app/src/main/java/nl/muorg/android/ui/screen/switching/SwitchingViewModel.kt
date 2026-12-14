package nl.muorg.android.ui.screen.switching

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import nl.muorg.android.data.api.schema.MuorgApi
import nl.muorg.android.data.preferences.AppPreferences
import nl.muorg.android.data.repository.LibraryRepository
import nl.muorg.android.player.PlayerController
import javax.inject.Inject

data class SwitchingUiState(
    /** Null until the new music source has been read from preferences. */
    val local: Boolean? = null,
    /** Set once the app state has been reset and the new source is ready. */
    val finished: Boolean = false,
)

/**
 * Shown fullscreen right after the user switches the music source (local
 * <-> server) when the new source was already configured. It wipes the
 * in-memory state that belonged to the old source — playback session and the
 * server catalog cache — waits for the new source to answer, then hands back
 * to the app, which reloads each screen from the new source.
 */
@HiltViewModel
class SwitchingViewModel @Inject constructor(
    private val preferences: AppPreferences,
    private val api: MuorgApi,
    private val libraryRepository: LibraryRepository,
    private val playerController: PlayerController,
) : ViewModel() {

    private val _uiState = MutableStateFlow(SwitchingUiState())
    val uiState: StateFlow<SwitchingUiState> = _uiState.asStateFlow()

    init {
        viewModelScope.launch {
            val local = preferences.musicMode.first() == "local"
            _uiState.update { it.copy(local = local) }

            // The queue and now-playing belonged to the old source.
            playerController.stopPlayback()
            // Server responses cached under the old source must not leak into
            // the new one.
            libraryRepository.clearCache()

            // Stay up at least briefly so an instant switch doesn't flash past.
            val minimumVisible = launch { delay(MIN_VISIBLE_MS) }
            if (!local) {
                // Give the server a moment to answer, so the first screen the
                // user sees is already populated. Bounded: an unreachable
                // server must not trap the user here.
                val deadline = System.currentTimeMillis() + WAIT_SERVER_MS
                while (System.currentTimeMillis() < deadline) {
                    val healthy = runCatching { api.health() }.getOrNull()?.isSuccessful == true
                    if (healthy) break
                    delay(POLL_MS)
                }
            }
            minimumVisible.join()
            _uiState.update { it.copy(finished = true) }
        }
    }

    companion object {
        const val MIN_VISIBLE_MS = 1_000L
        const val POLL_MS = 1_500L
        const val WAIT_SERVER_MS = 30_000L
    }
}
