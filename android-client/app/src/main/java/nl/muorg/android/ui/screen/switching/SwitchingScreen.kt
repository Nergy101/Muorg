package nl.muorg.android.ui.screen.switching

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import nl.muorg.android.ui.component.OnboardingHeadline
import nl.muorg.android.ui.component.OnboardingPage
import nl.muorg.android.ui.component.OnboardingScreen
import nl.muorg.android.ui.component.OrcMotion
import nl.muorg.android.ui.component.OrcPortrait
import nl.muorg.android.ui.component.OrcStage
import nl.muorg.android.ui.component.OrcVariant
import nl.muorg.android.ui.component.drawOnboardingRings
import nl.muorg.android.ui.theme.OnboardingBrand
import nl.muorg.android.ui.theme.OnboardingType

/**
 * Fullscreen "Switching over…" shown after a music-source switch when the new
 * source was already configured. [SwitchingViewModel] resets the app state and
 * waits for the new source; then [onFinished] hands back to the app.
 */
@Composable
fun SwitchingScreen(
    onFinished: () -> Unit,
    viewModel: SwitchingViewModel = hiltViewModel(),
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()

    LaunchedEffect(state.finished) {
        if (state.finished) onFinished()
    }

    OnboardingScreen {
        val local = state.local ?: return@OnboardingScreen
        OnboardingPage(top = 60.dp, bottom = 24.dp) {
            Spacer(Modifier.weight(1f))

            Box(
                modifier = Modifier.drawBehind {
                    drawOnboardingRings(Offset(size.width / 2f, size.height / 2f))
                },
            ) {
                OrcStage(
                    color = if (local) OnboardingBrand.LocalStage else OnboardingBrand.ServerStage,
                    modifier = Modifier.size(176.dp),
                ) {
                    if (local) {
                        OrcPortrait(
                            OrcVariant.RecordSnack,
                            OrcVariant.RecordSnack.description,
                            motion = OrcMotion.Hop(),
                        )
                    } else {
                        OrcPortrait(
                            OrcVariant.ServerTinker,
                            OrcVariant.ServerTinker.description,
                            motion = OrcMotion.Wiggle,
                        )
                    }
                }
            }

            Spacer(Modifier.height(28.dp))

            OnboardingHeadline(
                text = "Switching over…",
                style = OnboardingType.Headline30,
            )

            Spacer(Modifier.height(10.dp))

            Text(
                text = if (local) "Loading your music from this device…"
                       else "Loading your library from your server…",
                style = OnboardingType.Body16,
                color = OnboardingBrand.Mist,
                textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth(),
            )

            Spacer(Modifier.weight(1.2f))
        }
    }
}
