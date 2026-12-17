package nl.muorg.android.ui.screen.wrapped

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import nl.muorg.android.data.WrappedLog
import nl.muorg.android.data.CombinedWrapped
import java.util.Calendar
import javax.inject.Inject

data class WrappedUiState(
    val year: Int = Calendar.getInstance().get(Calendar.YEAR),
    val data: CombinedWrapped? = null,
    val isLoading: Boolean = true,
    val error: String? = null,
)

private const val MIN_YEAR = 1970

/**
 * Loads the combined Wrapped report for one year via [WrappedLog] — the
 * server's /api/stats/wrapped with this device's unsynced events merged in, or
 * a local-only report when no server is configured/reachable.
 */
@HiltViewModel
class WrappedViewModel @Inject constructor(
    private val wrappedLog: WrappedLog,
) : ViewModel() {

    private val maxYear = Calendar.getInstance().get(Calendar.YEAR) + 1

    private val _uiState = MutableStateFlow(WrappedUiState())
    val uiState: StateFlow<WrappedUiState> = _uiState.asStateFlow()

    init {
        load(_uiState.value.year)
    }

    fun load(year: Int) {
        viewModelScope.launch {
            _uiState.update { it.copy(year = year, isLoading = true, error = null) }
            val result = runCatching { wrappedLog.getCombinedWrapped(year) }
            _uiState.update { state ->
                result.fold(
                    onSuccess = { data -> state.copy(isLoading = false, data = data, error = null) },
                    onFailure = { e ->
                        state.copy(
                            isLoading = false,
                            data = null,
                            error = e.message ?: "Could not load the Wrapped report.",
                        )
                    },
                )
            }
        }
    }

    fun goYear(delta: Int) {
        val current = _uiState.value.year
        val next = (current + delta).coerceIn(MIN_YEAR, maxYear)
        if (next != current) load(next)
    }

    fun refresh() = load(_uiState.value.year)
}
