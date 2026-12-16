package dev.vpay.tauri.checkout

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.lerp
import kotlin.math.max
import kotlin.math.min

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

/** The accent the approved design was drawn with: its dark scheme is what this seed grows into. */
internal val DESIGN_SEED = Color(0xFFA5D395)

/**
 * `a` toward `b` by `t`, channel by channel in sRGB: the mix CSS's `color-mix`
 * does, and the one the mockups were drawn with. (Compose's own `lerp` mixes in
 * Oklab, which lands elsewhere.)
 */
internal fun mix(a: Color, b: Color, t: Float): Color =
  Color(
    a.red + (b.red - a.red) * t,
    a.green + (b.green - a.green) * t,
    a.blue + (b.blue - a.blue) * t,
  )

/**
 * A surface that follows the seed. It is [target] when the seed is the one the
 * design was drawn with ([DESIGN_SEED]), and from there a [tint] share of
 * whatever seed the host passes over an anchor that is near-neutral and dark.
 * Solving for the anchor (instead of picking neutrals by eye) is what makes
 * the approved mockup's colours come out exactly for its own seed.
 */
private fun follow(target: Long, tint: Float, seed: Color): Color {
  val want = Color(0xFF000000 or target)
  fun anchor(w: Float, s: Float) = ((w - tint * s) / (1f - tint)).coerceIn(0f, 1f)
  val base =
    Color(
      anchor(want.red, DESIGN_SEED.red),
      anchor(want.green, DESIGN_SEED.green),
      anchor(want.blue, DESIGN_SEED.blue),
    )
  return mix(base, seed, tint)
}

/** The hue of a colour in degrees, 0 for a grey. */
internal fun hueOf(c: Color): Float {
  val mx = max(c.red, max(c.green, c.blue))
  val mn = min(c.red, min(c.green, c.blue))
  val d = mx - mn
  if (d == 0f) return 0f
  val h =
    when (mx) {
      c.red -> ((c.green - c.blue) / d) % 6f
      c.green -> (c.blue - c.red) / d + 2f
      else -> (c.red - c.green) / d + 4f
    }
  return ((h * 60f) + 360f) % 360f
}

/**
 * The text on the accent: a deep tone of the accent's own hue, or near-white
 * on a dark accent. The hue is shifted 7.5 degrees because tonal palettes drift
 * as they darken; with that, the design's accent gets its `#11380b` exactly.
 */
internal fun onAccent(accent: Color): Color =
  if (accent.luminance() > 0.3f) {
    Color.hsl((hueOf(accent) + 7.5f) % 360f, 0.67f, 0.131f)
  } else {
    Color.hsl(hueOf(accent), 0.30f, 0.97f)
  }

/** The order strip's tint: the accent over the sheet, a quarter of it in the dark. */
internal fun ColorScheme.orderStrip(): Color =
  mix(surface, primary, if (surface.luminance() < 0.5f) 0.26f else 0.16f)

/**
 * A Material 3 colour scheme grown from one seed colour: the primary roles are
 * the seed and tints and shades of it, the surfaces are the seed at a whisper
 * over white or near-black. Hand-built so the plugin needs no colour-science
 * dependency; the contrast of text on every container is checked by the roles
 * (`on*` is white or black by the container's luminance).
 *
 * The dark scheme is the approved design's: for [DESIGN_SEED] it is exactly
 * `#171c15` for the sheet, `#1e241b`, `#2e362a` and `#3d4738` for the
 * containers, `#e1e4da` and `#b9c1b1` for text and `#a5d395` and `#11380b` for
 * the accent and the text on it.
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
    val primary = if (seed.luminance() < 0.25f) lerp(seed, white, 0.55f) else seed
    val sheet = follow(0x171c15, 0.06f, seed)
    val secondary = lerp(primary, Color(0xFFC4C6D0), 0.6f)
    val tertiary = lerp(primary, Color(0xFFFFB4A1), 0.55f)
    darkColorScheme(
      primary = primary,
      onPrimary = onAccent(primary),
      primaryContainer = mix(sheet, primary, 0.26f),
      onPrimaryContainer = lerp(primary, white, 0.6f),
      secondary = secondary,
      onSecondary = on(secondary),
      secondaryContainer = lerp(secondary, black, 0.7f),
      onSecondaryContainer = lerp(secondary, white, 0.7f),
      tertiary = tertiary,
      onTertiary = on(tertiary),
      tertiaryContainer = lerp(tertiary, black, 0.7f),
      onTertiaryContainer = lerp(tertiary, white, 0.7f),
      background = sheet,
      onBackground = follow(0xe1e4da, 0.04f, seed),
      surface = sheet,
      onSurface = follow(0xe1e4da, 0.04f, seed),
      surfaceVariant = follow(0x2e362a, 0.09f, seed),
      onSurfaceVariant = follow(0xb9c1b1, 0.05f, seed),
      surfaceContainerLowest = follow(0x0a0d09, 0.03f, seed),
      surfaceContainerLow = sheet,
      surfaceContainer = follow(0x1e241b, 0.07f, seed),
      surfaceContainerHigh = follow(0x2e362a, 0.09f, seed),
      surfaceContainerHighest = follow(0x3d4738, 0.11f, seed),
      outline = lerp(Color(0xFF90909A), primary, 0.2f),
      outlineVariant = lerp(Color(0xFF45464F), primary, 0.2f),
      error = Color(0xFFFFB4AB),
      onError = Color(0xFF690005),
      errorContainer = Color(0xFF4A1C19),
      onErrorContainer = Color(0xFFFFDAD6),
    )
  }
}
