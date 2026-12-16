package dev.vpay.tauri.checkout

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * The sheet's own icons: outlines on a 24 unit grid, the same ones the approved
 * design was drawn with, so a glyph here is the glyph in the mockup. Stroked
 * paths, drawn at any size; nothing is bundled as an image.
 */
private val PATHS: Map<String, String> =
  mapOf(
    "back" to "M19 12H5M11 6l-6 6 6 6",
    "close" to "M6 6l12 12M18 6L6 18",
    "chevron" to "M9 6l6 6-6 6",
    "card" to "M5.5 5.5h13a2.5 2.5 0 0 1 2.5 2.5v8a2.5 2.5 0 0 1 -2.5 2.5h-13a2.5 2.5 0 0 1 -2.5 -2.5v-8a2.5 2.5 0 0 1 2.5 -2.5zM3 10h18M7 15h3",
    "phone" to "M9 2.5h6a2.5 2.5 0 0 1 2.5 2.5v14a2.5 2.5 0 0 1 -2.5 2.5h-6a2.5 2.5 0 0 1 -2.5 -2.5v-14a2.5 2.5 0 0 1 2.5 -2.5zM10.5 18.5h3",
    "calendar" to "M6 5h12a2.5 2.5 0 0 1 2.5 2.5v10a2.5 2.5 0 0 1 -2.5 2.5h-12a2.5 2.5 0 0 1 -2.5 -2.5v-10a2.5 2.5 0 0 1 2.5 -2.5zM3.5 10h17M8 3v4M16 3v4",
    "clock" to "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0zM12 7v5l3 2",
    "help" to "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0zM9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .8-1 1.5v.7M12 17h.01",
    "receipt" to "M6 3h12v18l-3-2-3 2-3-2-3 2zM9 8h6M9 12h6",
    "lock" to "M7 11h10a2 2 0 0 1 2 2v6a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-6a2 2 0 0 1 2 -2zM8 11V8a4 4 0 0 1 8 0v3",
    "check" to "M5 12.5l4.5 4.5L19 7.5",
    "bookmark" to "M7 3.5h10v17l-5-3.5-5 3.5z",
    "search" to "M4.5 11a6.5 6.5 0 1 0 13 0a6.5 6.5 0 1 0 -13 0zM16 16l4.5 4.5",
    "down" to "M7 10l5 5 5-5",
    "alert" to "M12 6.5v7M12 17.5v.01",
  )

/** The names the core may send as a tile's `glyph`, and the sheet's own icons. */
internal val GLYPHS: Set<String> = PATHS.keys

@Composable
internal fun Glyph(name: String, size: Dp, color: Color, stroke: Float = 2f, modifier: Modifier = Modifier) {
  val path = remember(name) { PATHS[name]?.let { PathParser().parsePathString(it).toPath() } ?: Path() }
  Canvas(modifier.size(size)) {
    val s = this.size.minDimension / 24f
    withTransform({ scale(s, s, pivot = Offset.Zero) }) {
      drawPath(
        path,
        color,
        style = Stroke(width = stroke, cap = StrokeCap.Round, join = StrokeJoin.Round),
      )
    }
  }
}
