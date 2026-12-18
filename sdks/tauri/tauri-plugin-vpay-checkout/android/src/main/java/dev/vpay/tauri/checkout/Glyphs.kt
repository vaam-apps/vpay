package dev.vpay.tauri.checkout

import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * The sheet's icons, and the only icons it draws: Feather (feathericons.com,
 * `feather-icons` 4.29.2, MIT). A 24 unit grid, a 2 unit stroke, round caps and
 * joins, no fill. Each Feather shape (line, polyline, rect, circle) is written
 * here as path data once, by hand, in the order Feather draws it; nothing is
 * generated at build time and nothing is bundled as an image. A new icon is a
 * new entry copied from Feather, never from another set (`verify-icons` fails
 * on `androidx.compose.material.icons`).
 *
 * The keys are the names the core may send as a tile's `glyph`, plus the
 * sheet's own chrome icons; the value is the Feather icon it stands for.
 */
private class FeatherIcon(val feather: String, vararg val paths: String)

private val FEATHER: Map<String, FeatherIcon> =
  mapOf(
    "back" to FeatherIcon("arrow-left", "M19 12L5 12", "M12 19L5 12L12 5"),
    "close" to FeatherIcon("x", "M18 6L6 18", "M6 6L18 18"),
    "chevron" to FeatherIcon("chevron-right", "M9 18L15 12L9 6"),
    "card" to FeatherIcon("credit-card", "M3 4h18a2 2 0 0 1 2 2v12a2 2 0 0 1 -2 2h-18a2 2 0 0 1 -2 -2v-12a2 2 0 0 1 2 -2z", "M1 10L23 10"),
    "phone" to FeatherIcon("smartphone", "M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-16a2 2 0 0 1 2 -2z", "M12 18L12.01 18"),
    "calendar" to FeatherIcon("calendar", "M5 4h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2z", "M16 2L16 6", "M8 2L8 6", "M3 10L21 10"),
    "clock" to FeatherIcon("clock", "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0z", "M12 6L12 12L16 14"),
    "help" to FeatherIcon("help-circle", "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0z", "M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3", "M12 17L12.01 17"),
    "receipt" to FeatherIcon("file-text", "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z", "M14 2L14 8L20 8", "M16 13L8 13", "M16 17L8 17", "M10 9L9 9L8 9"),
    "lock" to FeatherIcon("lock", "M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-7a2 2 0 0 1 2 -2z", "M7 11V7a5 5 0 0 1 10 0v4"),
    "check" to FeatherIcon("check", "M20 6L9 17L4 12"),
    "bookmark" to FeatherIcon("bookmark", "M19 21l-7-5-7 5V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2z"),
    "search" to FeatherIcon("search", "M3 11a8 8 0 1 0 16 0a8 8 0 1 0 -16 0z", "M21 21L16.65 16.65"),
    "down" to FeatherIcon("chevron-down", "M6 9L12 15L18 9"),
    "reload" to FeatherIcon("rotate-cw", "M23 4L23 10L17 10", "M20.49 15a9 9 0 1 1 -2.12 -9.36L23 10"),
    "alert" to FeatherIcon("alert-circle", "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0z", "M12 8L12 12", "M12 16L12.01 16"),
  )

private fun FeatherIcon.toImageVector(): ImageVector =
  ImageVector.Builder(
      name = "feather-$feather",
      defaultWidth = 24.dp,
      defaultHeight = 24.dp,
      viewportWidth = 24f,
      viewportHeight = 24f,
    )
    .apply {
      for (d in paths) {
        addPath(
          pathData = PathParser().parsePathString(d).toNodes(),
          stroke = SolidColor(Color.Black),
          strokeLineWidth = 2f,
          strokeLineCap = StrokeCap.Round,
          strokeLineJoin = StrokeJoin.Round,
        )
      }
    }
    .build()

/** The names the core may send as a tile's `glyph`, and the sheet's own icons. */
internal val GLYPHS: Set<String> = FEATHER.keys

@Composable
internal fun Glyph(name: String, size: Dp, color: Color, modifier: Modifier = Modifier) {
  val vector = remember(name) { FEATHER[name]?.toImageVector() } ?: return
  Icon(vector, contentDescription = null, tint = color, modifier = modifier.size(size))
}
