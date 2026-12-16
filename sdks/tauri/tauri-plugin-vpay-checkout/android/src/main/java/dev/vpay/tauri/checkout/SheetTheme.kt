package dev.vpay.tauri.checkout

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.lerp

/** The app's look as the Rust side sends it (`{primary: "#RRGGBB", dark: bool}`). */
internal data class ThemeSpec(val primary: String?, val dark: Boolean?)

/** Used when neither the app nor the deployment names a colour. */
private val DEFAULT_SEED = Color(0xFF3B5BDB)

internal fun parseColor(hex: String?): Color? {
  val h = hex?.trim()?.removePrefix("#") ?: return null
  if (h.length != 6) return null
  val rgb = h.toLongOrNull(16) ?: return null
  return Color(0xFF000000 or rgb)
}

/**
 * The seed colour: the app's own, else the deployment's `branding.primary_color`,
 * else a default.
 */
internal fun seedFor(theme: ThemeSpec?, deploymentAccent: String?): Color =
  parseColor(theme?.primary) ?: parseColor(deploymentAccent) ?: DEFAULT_SEED

/**
 * A Material 3 colour scheme grown from one seed colour: the primary roles are
 * the seed and tints and shades of it, the surfaces are the seed at a whisper
 * over white or near-black. Hand-built so the plugin needs no colour-science
 * dependency; the contrast of text on every container is checked by the roles
 * (`on*` is white or black by the container's luminance).
 */
internal fun schemeFor(seed: Color, dark: Boolean): ColorScheme {
  fun on(c: Color) = if (c.luminance() > 0.45f) Color(0xFF111318) else Color.White
  val white = Color.White
  val black = Color.Black
  return if (!dark) {
    val primary = if (seed.luminance() > 0.6f) lerp(seed, black, 0.35f) else seed
    val container = lerp(primary, white, 0.82f)
    val secondary = lerp(primary, Color(0xFF5F6368), 0.65f)
    val tertiary = lerp(primary, Color(0xFFB4533A), 0.55f)
    lightColorScheme(
      primary = primary,
      onPrimary = on(primary),
      primaryContainer = container,
      onPrimaryContainer = lerp(primary, black, 0.7f),
      secondary = secondary,
      onSecondary = on(secondary),
      secondaryContainer = lerp(secondary, white, 0.85f),
      onSecondaryContainer = lerp(secondary, black, 0.7f),
      tertiary = tertiary,
      onTertiary = on(tertiary),
      tertiaryContainer = lerp(tertiary, white, 0.85f),
      onTertiaryContainer = lerp(tertiary, black, 0.7f),
      background = lerp(white, primary, 0.02f),
      onBackground = Color(0xFF1B1B1F),
      surface = lerp(white, primary, 0.02f),
      onSurface = Color(0xFF1B1B1F),
      surfaceVariant = lerp(white, primary, 0.10f),
      onSurfaceVariant = Color(0xFF45464F),
      surfaceContainerLowest = white,
      surfaceContainerLow = lerp(white, primary, 0.04f),
      surfaceContainer = lerp(white, primary, 0.07f),
      surfaceContainerHigh = lerp(white, primary, 0.10f),
      surfaceContainerHighest = lerp(white, primary, 0.13f),
      outline = lerp(Color(0xFF767680), primary, 0.2f),
      outlineVariant = lerp(Color(0xFFC6C6D0), primary, 0.2f),
      error = Color(0xFFBA1A1A),
      onError = white,
      errorContainer = Color(0xFFFFDAD6),
      onErrorContainer = Color(0xFF410002),
    )
  } else {
    val primary = if (seed.luminance() < 0.25f) lerp(seed, white, 0.55f) else lerp(seed, white, 0.25f)
    val container = lerp(seed, black, 0.35f)
    val secondary = lerp(primary, Color(0xFFC4C6D0), 0.6f)
    val tertiary = lerp(primary, Color(0xFFFFB4A1), 0.55f)
    darkColorScheme(
      primary = primary,
      onPrimary = on(primary),
      primaryContainer = container,
      onPrimaryContainer = lerp(primary, white, 0.6f),
      secondary = secondary,
      onSecondary = on(secondary),
      secondaryContainer = lerp(secondary, black, 0.7f),
      onSecondaryContainer = lerp(secondary, white, 0.7f),
      tertiary = tertiary,
      onTertiary = on(tertiary),
      tertiaryContainer = lerp(tertiary, black, 0.7f),
      onTertiaryContainer = lerp(tertiary, white, 0.7f),
      background = lerp(Color(0xFF121317), primary, 0.04f),
      onBackground = Color(0xFFE3E2E6),
      surface = lerp(Color(0xFF121317), primary, 0.04f),
      onSurface = Color(0xFFE3E2E6),
      surfaceVariant = lerp(Color(0xFF45464F), primary, 0.08f),
      onSurfaceVariant = Color(0xFFC6C6D0),
      surfaceContainerLowest = lerp(Color(0xFF0D0E12), primary, 0.03f),
      surfaceContainerLow = lerp(Color(0xFF1A1B20), primary, 0.05f),
      surfaceContainer = lerp(Color(0xFF1E1F24), primary, 0.06f),
      surfaceContainerHigh = lerp(Color(0xFF292A2F), primary, 0.07f),
      surfaceContainerHighest = lerp(Color(0xFF34343A), primary, 0.08f),
      outline = lerp(Color(0xFF90909A), primary, 0.2f),
      outlineVariant = lerp(Color(0xFF45464F), primary, 0.2f),
      error = Color(0xFFFFB4AB),
      onError = Color(0xFF690005),
      errorContainer = Color(0xFF93000A),
      onErrorContainer = Color(0xFFFFDAD6),
    )
  }
}
