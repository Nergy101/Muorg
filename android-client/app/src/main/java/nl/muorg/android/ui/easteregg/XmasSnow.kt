package nl.muorg.android.ui.easteregg

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import java.util.Calendar
import kotlin.random.Random

/** Festive window: 10 December up to and including 10 January, every year. */
fun xmasInSeason(now: Calendar = Calendar.getInstance()): Boolean {
    val month = now.get(Calendar.MONTH) // 0 = January, 11 = December
    val day = now.get(Calendar.DAY_OF_MONTH)
    if (month == Calendar.DECEMBER) return day >= 10
    if (month == Calendar.JANUARY) return day <= 10
    return false
}

/** Effective on/off for a persisted mode: "on"/"off" win, "auto" means the festive window. */
fun xmasEnabled(mode: String, now: Calendar = Calendar.getInstance()): Boolean = when (mode) {
    "on" -> true
    "off" -> false
    else -> xmasInSeason(now)
}

private data class Flake(
    val x: Float,
    val y: Float,
    val r: Float,
    val speed: Float,
    val drift: Float,
    val alpha: Float,
)

/**
 * Full-screen snowfall overlay, drawn on top of the app when X-mas styling is
 * enabled. Purely decorative: it swallows no pointer input. The caller skips
 * it when reduce-motion is on (like the desktop client's prefers-reduced-motion).
 */
@Composable
fun XmasSnowOverlay() {
    val density = LocalDensity.current
    val flakes = remember {
        List(90) {
            Flake(
                x = Random.nextFloat(),
                y = Random.nextFloat(),
                r = 0.8f + Random.nextFloat() * 2.2f,
                // Fraction of the screen height a flake covers per 16s cycle:
                // ~4–8%/s, matching the desktop client's snowfall pace.
                speed = 0.6f + Random.nextFloat() * 0.7f,
                drift = Random.nextFloat() * 6.28f,
                alpha = 0.35f + Random.nextFloat() * 0.55f,
            )
        }
    }
    val transition = rememberInfiniteTransition(label = "xmas-snow")
    val t by transition.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 16000, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "xmas-t",
    )
    // Not clickable, so touches fall through to the content underneath.
    Canvas(modifier = Modifier.fillMaxSize()) {
        val w = size.width
        val h = size.height
        flakes.forEach { f ->
            val y = ((f.y + f.speed * t) % 1f) * h
            val x = (f.x + kotlin.math.sin(f.drift + t * 6.28f) * 0.012f).let { if (it < 0) it + 1f else it } * w
            drawCircle(
                color = Color.White.copy(alpha = f.alpha),
                radius = with(density) { f.r.dp.toPx() },
                center = Offset(x, y),
            )
        }
    }
}
