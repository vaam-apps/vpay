@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package dev.vpay.tauri.checkout

import android.graphics.BitmapFactory
import android.util.Base64
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt

/** What the sheet is showing, observable by Compose. */
@Stable
internal class SheetUiState {
  var view: Screen? by mutableStateOf(null)
  var visible: Boolean by mutableStateOf(false)
}

/** Everything a tap can do. Each maps to one input of the core, or closes the sheet. */
internal interface SheetActions {
  fun selectMethod(code: String)
  fun setField(value: String)
  fun setRemember(remember: Boolean)
  fun openCountries()
  fun searchCountries(query: String)
  fun pickCountry(region: String)
  fun change(target: String)
  fun next()
  fun back()
  fun pay()

  /** The payer wants out: before Pay it leaves, while waiting the core asks "Stop waiting?". */
  fun cancel()
  fun keepWaiting()
  fun stopWaiting()
  fun tryAgain()
  fun otherMethod()

  /** The bank's page started loading `url`: the core answers with the bar's host and path. */
  fun bankPage(url: String)

  /** The bank's page reached the return URL: the core reads the payment's outcome. */
  fun bankReturned()

  /** The result page's own close: ends the core if it is still open, then the sheet. */
  fun leave()
}

// --- the approved design's measures ---------------------------------------------

private val Medium = FontWeight.Medium
internal val TitleStyle = TextStyle(fontSize = 28.sp, lineHeight = 36.sp, fontWeight = Medium)
internal val SupportStyle = TextStyle(fontSize = 15.sp, lineHeight = 22.sp)
internal val RowLabelStyle = TextStyle(fontSize = 13.sp, lineHeight = 16.sp)
internal val RowValueStyle = TextStyle(fontSize = 16.sp, lineHeight = 22.sp)
internal val RowTitleStyle = TextStyle(fontSize = 17.sp, lineHeight = 24.sp, fontWeight = Medium)
internal val RowSubtitleStyle = TextStyle(fontSize = 14.sp, lineHeight = 20.sp)

private val SheetTop = 40.dp

/** Below this much window above the keyboard the sheet gives up its 40 dp of host showing over it. */
private val ShortWindow = 520.dp

/**
 * How far the sheet clears the bottom of the window, in pixels: [lift] is what
 * the whole sheet rises by (the keyboard, outside the surface) and [inside] is
 * what is left for the navigation bar under the page, inside the surface.
 *
 * The sheet is a view over the host activity's content, so its bottom edge is
 * not always the window's: a host that has already moved its content above the
 * keyboard (a window that resizes, a view that pads itself) leaves [gap] pixels
 * of window under the sheet. The keyboard (and the navigation bar) only matter
 * for the part that reaches into the sheet, `inset - gap`; taking the whole
 * inset off again would count the keyboard twice and leave no sheet.
 *
 * The keyboard's inset already spans the navigation bar, so the bar only adds
 * what the keyboard does not cover.
 */
internal data class BottomClearance(val lift: Int, val inside: Int)

internal fun bottomClearance(ime: Int, navigationBar: Int, gap: Int): BottomClearance {
  val lift = (ime - gap).coerceAtLeast(0)
  val total = (maxOf(ime, navigationBar) - gap).coerceAtLeast(0)
  return BottomClearance(lift, total - lift)
}

@Composable
internal fun CheckoutOverlay(
  ui: SheetUiState,
  theme: ThemeSpec?,
  fullScreen: Boolean,
  allowInsecure: Boolean,
  systemDark: Boolean,
  actions: SheetActions,
) {
  val view = ui.view
  val seed = seedFor(theme, view?.accent())
  val dark = theme?.dark ?: systemDark
  val scheme = remember(seed, dark) { schemeFor(seed, dark) }
  val shapes =
    remember {
      Shapes(
        extraSmall = RoundedCornerShape(8.dp),
        small = RoundedCornerShape(12.dp),
        medium = RoundedCornerShape(20.dp),
        large = RoundedCornerShape(28.dp),
        extraLarge = RoundedCornerShape(36.dp),
      )
    }
  MaterialExpressiveTheme(
    colorScheme = scheme,
    motionScheme = MotionScheme.expressive(),
    shapes = shapes,
  ) {
    val motion = MaterialTheme.motionScheme
    val density = LocalDensity.current
    val window = LocalView.current
    // The pixels of window under this overlay: zero when the host lets it run to
    // the window's bottom, the keyboard's height when the host already sits above it.
    var gap by remember { mutableIntStateOf(0) }
    val clearance =
      bottomClearance(
        ime = WindowInsets.ime.getBottom(density),
        navigationBar = WindowInsets.navigationBars.getBottom(density),
        gap = gap,
      )
    BoxWithConstraints(
      Modifier.fillMaxSize().onGloballyPositioned {
        gap = (window.rootView.height - it.boundsInWindow().bottom).roundToInt().coerceAtLeast(0)
      },
    ) {
      val topInset = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
      // With the keyboard up on a short phone the sheet takes the room it has.
      val short = maxHeight - with(density) { clearance.lift.toDp() } < ShortWindow
      val top = if (fullScreen) 0.dp else if (short) topInset + 8.dp else maxOf(SheetTop, topInset + 12.dp)
      val sheetHeight = maxHeight - top
      val scrim = Color.Black.copy(alpha = 0.40f)

      AnimatedVisibility(
        visible = ui.visible,
        enter = fadeIn(motion.defaultEffectsSpec()),
        exit = fadeOut(motion.defaultEffectsSpec()),
      ) {
        Box(
          Modifier.fillMaxSize().background(scrim).pointerInput(Unit) {
            detectTapGestures { actions.cancel() }
          },
        )
      }

      var drag by remember { mutableFloatStateOf(0f) }
      val scope = rememberCoroutineScope()
      val threshold = with(LocalDensity.current) { 140.dp.toPx() }

      AnimatedVisibility(
        visible = ui.visible,
        modifier =
          Modifier
            .align(Alignment.BottomCenter)
            .padding(bottom = with(density) { clearance.lift.toDp() }),
        enter = slideInVertically(motion.defaultSpatialSpec()) { it },
        exit = slideOutVertically(motion.fastSpatialSpec()) { it },
      ) {
        Surface(
          modifier =
            Modifier
              .then(
                if (fullScreen) {
                  Modifier.fillMaxSize()
                } else {
                  Modifier.fillMaxWidth().widthIn(max = 640.dp).height(sheetHeight)
                },
              )
              .offset { IntOffset(0, drag.roundToInt().coerceAtLeast(0)) }
              // A tap on the sheet is the sheet's, not the scrim's.
              .pointerInput(Unit) { detectTapGestures { } },
          shape =
            if (fullScreen) RoundedCornerShape(0.dp) else RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
          color = MaterialTheme.colorScheme.surface,
          contentColor = MaterialTheme.colorScheme.onSurface,
        ) {
          Column(
            Modifier
              .then(if (fullScreen) Modifier.statusBarsPadding() else Modifier)
              .padding(bottom = with(density) { clearance.inside.toDp() }),
          ) {
            // The drag handle: dragging it down cancels, like a swipe on a sheet.
            Box(
              Modifier
                .fillMaxWidth()
                .height(28.dp)
                .pointerInput(Unit) {
                  detectVerticalDragGestures(
                    onDragEnd = {
                      if (drag > threshold) {
                        actions.cancel()
                      }
                      val from = drag
                      scope.launch { Animatable(from).animateTo(0f) { drag = value } }
                    },
                    onDragCancel = { drag = 0f },
                    onVerticalDrag = { _, dy -> drag = (drag + dy).coerceAtLeast(0f) },
                  )
                },
              contentAlignment = Alignment.Center,
            ) {
              Box(
                Modifier
                  .width(32.dp)
                  .height(4.dp)
                  .clip(RoundedCornerShape(2.dp))
                  .background(MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.4f)),
              )
            }
            if (view != null) {
              Box(Modifier.weight(1f)) { Pages(view, actions, allowInsecure, motion) }
            }
          }
        }
      }

      // "Stop waiting?" is a dialog over everything, the scrim included.
      val stop = (view as? Screen.Waiting)?.stop
      if (stop != null && ui.visible) {
        StopDialogUi(stop, actions)
      }
    }
  }
}

@Composable
private fun Pages(
  view: Screen,
  actions: SheetActions,
  allowInsecure: Boolean,
  motion: MotionScheme,
) {
  AnimatedContent(
    targetState = view,
    contentKey = { it.key },
    transitionSpec = {
      val forward = targetState.order >= initialState.order
      val slide = if (forward) 1 else -1
      ContentTransform(
        targetContentEnter =
          slideInHorizontally(motion.defaultSpatialSpec()) { slide * it / 3 } +
            fadeIn(motion.defaultEffectsSpec()),
        initialContentExit =
          slideOutHorizontally(motion.defaultSpatialSpec()) { -slide * it / 3 } +
            fadeOut(motion.fastEffectsSpec()),
      )
    },
    label = "checkout-page",
  ) { page ->
    when (page) {
      is Screen.Loading -> Busy(page.text, null, actions)
      is Screen.Confirming -> Busy(page.text, page.chrome, actions, canLeave = false)
      is Screen.ChooseMethod -> ChoosePage(page, actions, allowInsecure)
      is Screen.Field -> FieldPageUi(page, actions)
      is Screen.Country -> CountryPageUi(page, actions)
      is Screen.Review -> ReviewPage(page, actions, allowInsecure)
      is Screen.Waiting -> WaitingPage(page, actions, allowInsecure)
      is Screen.BankCheck -> BankCheckPage(page, actions)
      is Screen.Done -> DonePage(page, actions, allowInsecure)
    }
  }
}

// --- the frame: top bar, order strip, heading, bottom actions -------------------

/**
 * Every page is this frame, in this order: the top bar (a Back circle only when
 * a previous page exists, and Close), the order strip, the page's own content
 * (it scrolls when it does not fit, and what is left over is the flexible gap)
 * and the bottom actions.
 */
@Composable
internal fun PageFrame(
  chrome: Chrome?,
  back: Boolean,
  onBack: () -> Unit,
  onClose: () -> Unit,
  closeLabel: String,
  allowInsecure: Boolean = false,
  scroll: Boolean = true,
  bottom: (@Composable ColumnScope.() -> Unit)? = null,
  content: @Composable ColumnScope.() -> Unit,
) {
  // With the keyboard open on a short phone, a page may have less than this
  // much height: the order strip then scrolls away with the page, so the field
  // and Continue keep the room.
  BoxWithConstraints(Modifier.fillMaxSize()) {
    val tight = scroll && maxHeight < TightPage
    Column(Modifier.fillMaxSize().padding(start = 16.dp, end = 16.dp, bottom = 24.dp)) {
      Row(
        Modifier.fillMaxWidth().height(48.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
      ) {
        if (back) {
          CircleButton("back", chrome?.backLabel ?: "", onBack)
        } else {
          Spacer(Modifier.width(48.dp))
        }
        CircleButton("close", closeLabel, onClose)
      }
      if (chrome != null && !tight) {
        Spacer(Modifier.height(12.dp))
        OrderStrip(chrome)
      }
      Column(
        Modifier.weight(1f).fillMaxWidth().then(
          if (scroll) Modifier.verticalScroll(rememberScrollState()) else Modifier,
        ),
      ) {
        if (chrome != null && tight) {
          Spacer(Modifier.height(12.dp))
          OrderStrip(chrome)
        }
        content()
      }
      if (bottom != null) {
        Column(
          Modifier.fillMaxWidth(),
          horizontalAlignment = Alignment.CenterHorizontally,
          verticalArrangement = Arrangement.spacedBy(8.dp),
          content = bottom,
        )
      }
    }
  }
}

/** Under this page height the order strip scrolls with the page instead of staying under the top bar. */
private val TightPage = 480.dp

@Composable
private fun CircleButton(glyph: String, label: String, onClick: () -> Unit) {
  Box(
    Modifier
      .size(48.dp)
      .clip(CircleShape)
      .background(MaterialTheme.colorScheme.surfaceContainerHigh)
      .clickable(role = Role.Button, onClick = onClick)
      .semantics { contentDescription = label },
    contentAlignment = Alignment.Center,
  ) {
    Glyph(glyph, 20.dp, MaterialTheme.colorScheme.onSurface)
  }
}

@Composable
private fun OrderStrip(c: Chrome) {
  val scheme = MaterialTheme.colorScheme
  Row(
    Modifier
      .fillMaxWidth()
      .height(64.dp)
      .clip(RoundedCornerShape(20.dp))
      .background(scheme.orderStrip())
      .padding(start = 12.dp, end = 16.dp),
    verticalAlignment = Alignment.CenterVertically,
    horizontalArrangement = Arrangement.spacedBy(12.dp),
  ) {
    Box(
      Modifier.size(40.dp).clip(RoundedCornerShape(12.dp)).background(scheme.primary),
      contentAlignment = Alignment.Center,
    ) {
      val logo = c.logoBase64?.let { rememberLogo(it) }
      if (logo != null) {
        Image(logo, contentDescription = null, modifier = Modifier.size(40.dp))
      } else {
        Text(
          c.initial,
          color = scheme.onPrimary,
          style = TextStyle(fontSize = 18.sp, fontWeight = FontWeight.Bold),
        )
      }
    }
    Column(Modifier.weight(1f)) {
      Text(
        c.merchant,
        style = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, fontWeight = Medium),
        maxLines = 1,
      )
      c.item?.let {
        Text(
          it,
          style = TextStyle(fontSize = 13.sp, lineHeight = 18.sp),
          color = scheme.onSurfaceVariant,
          maxLines = 1,
        )
      }
    }
    Text(
      c.amountText,
      style =
        TextStyle(
          fontSize = 20.sp,
          fontWeight = FontWeight.SemiBold,
          fontFeatureSettings = "tnum",
        ),
      maxLines = 1,
    )
  }
}

@Composable
private fun rememberLogo(base64: String): ImageBitmap? =
  remember(base64) {
    try {
      val bytes = Base64.decode(base64, Base64.DEFAULT)
      BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
    } catch (_: IllegalArgumentException) {
      // An undecodable logo is simply not drawn: the initial is.
      null
    }
  }

/** The status tile, the title and the supporting text. */
@Composable
internal fun Heading(
  title: String,
  support: String? = null,
  status: String? = null,
) {
  val scheme = MaterialTheme.colorScheme
  Column(Modifier.padding(top = 28.dp)) {
    if (status != null) {
      StatusTile(status)
      Spacer(Modifier.height(16.dp))
    }
    Text(title, style = TitleStyle, modifier = Modifier.semantics { heading() })
    if (!support.isNullOrEmpty()) {
      Text(
        support,
        style = SupportStyle,
        color = scheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 6.dp),
      )
    }
  }
}

/** The 72dp tile over a heading: waiting, done, error or stopped. */
@Composable
private fun StatusTile(kind: String) {
  val scheme = MaterialTheme.colorScheme
  val background =
    when (kind) {
      "done" -> scheme.primary
      "error" -> scheme.errorContainer
      "neutral" -> scheme.surfaceContainerHigh
      else -> scheme.orderStrip()
    }
  Box(
    Modifier.size(72.dp).clip(RoundedCornerShape(24.dp)).background(background),
    contentAlignment = Alignment.Center,
  ) {
    when (kind) {
      "done" -> Glyph("check", 36.dp, scheme.onPrimary)
      "error" -> Glyph("alert", 36.dp, scheme.onErrorContainer)
      "neutral" -> Glyph("close", 36.dp, scheme.onSurfaceVariant)
      else -> Spinner(36.dp, scheme.primary)
    }
  }
}

/** A quarter-open ring turning once every 1.2 seconds. */
@Composable
internal fun Spinner(size: androidx.compose.ui.unit.Dp, color: Color) {
  val turn by
    rememberInfiniteTransition(label = "spinner")
      .animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(tween(1200, easing = LinearEasing), RepeatMode.Restart),
        label = "turn",
      )
  Canvas(Modifier.size(size).rotate(turn)) {
    val unit = this.size.minDimension / 24f
    val width = 2.6f * unit
    val inset = 3f * unit
    drawArc(
      color = color,
      startAngle = -90f,
      sweepAngle = 270f,
      useCenter = false,
      topLeft = Offset(inset, inset),
      size = Size(this.size.minDimension - 2 * inset, this.size.minDimension - 2 * inset),
      style = Stroke(width = width, cap = StrokeCap.Round),
    )
  }
}

// --- buttons ----------------------------------------------------------------------

/** The one primary action of a page: a 64dp pill in the accent. */
@Composable
internal fun PrimaryButton(text: String, onClick: () -> Unit, glyph: String? = null) {
  Button(
    onClick = onClick,
    modifier = Modifier.fillMaxWidth().height(64.dp),
    shapes = ButtonDefaults.shapes(),
    contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 24.dp),
  ) {
    if (glyph != null) {
      Glyph(glyph, 22.dp, MaterialTheme.colorScheme.onPrimary)
      Spacer(Modifier.width(10.dp))
    }
    Text(text, style = TextStyle(fontSize = 18.sp, fontWeight = FontWeight.SemiBold))
  }
}

/** The optional text button under the primary one. */
@Composable
internal fun SecondaryButton(text: String, onClick: () -> Unit) {
  TextButton(onClick = onClick, modifier = Modifier.height(48.dp)) {
    Text(text, style = TextStyle(fontSize = 16.sp, fontWeight = Medium))
  }
}

// --- the dialog -------------------------------------------------------------------

@Composable
private fun StopDialogUi(d: StopDialog, actions: SheetActions) {
  val scheme = MaterialTheme.colorScheme
  Box(
    Modifier
      .fillMaxSize()
      .background(Color.Black.copy(alpha = 0.6f))
      .pointerInput(Unit) { detectTapGestures { actions.keepWaiting() } },
    contentAlignment = Alignment.Center,
  ) {
    Column(
      Modifier
        .padding(horizontal = 24.dp)
        .fillMaxWidth()
        .widthIn(max = 560.dp)
        .clip(RoundedCornerShape(28.dp))
        .background(scheme.surfaceContainerHigh)
        .pointerInput(Unit) { detectTapGestures { } }
        .padding(24.dp)
        .semantics { contentDescription = d.title },
      verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
      Text(
        d.title,
        style = TextStyle(fontSize = 24.sp, lineHeight = 32.sp, fontWeight = Medium),
        modifier = Modifier.semantics { heading() },
      )
      Text(d.body, style = SupportStyle, color = scheme.onSurfaceVariant)
      Row(
        Modifier.fillMaxWidth().padding(top = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
        verticalAlignment = Alignment.CenterVertically,
      ) {
        TextButton(onClick = actions::stopWaiting, modifier = Modifier.height(48.dp)) {
          Text(d.stopLabel, style = TextStyle(fontSize = 15.sp, fontWeight = Medium))
        }
        Button(
          onClick = actions::keepWaiting,
          modifier = Modifier.height(48.dp),
          shapes = ButtonDefaults.shapes(),
          contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 24.dp),
        ) {
          Text(d.keepLabel, style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.SemiBold))
        }
      }
    }
  }
}

// --- a busy page ------------------------------------------------------------------

@Composable
private fun Busy(text: String, chrome: Chrome?, actions: SheetActions, canLeave: Boolean = true) {
  // Back while a request is in flight does nothing: the answer is on its way.
  BackHandler { if (canLeave) actions.cancel() }
  PageFrame(
    chrome = chrome,
    back = false,
    onBack = actions::back,
    onClose = { if (canLeave) actions.cancel() },
    closeLabel = chrome?.closeLabel ?: "",
    scroll = false,
  ) {
    Column(
      Modifier.fillMaxWidth().weight(1f),
      horizontalAlignment = Alignment.CenterHorizontally,
      verticalArrangement = Arrangement.Center,
    ) {
      Spinner(48.dp, MaterialTheme.colorScheme.primary)
      Spacer(Modifier.height(20.dp))
      Text(text, style = SupportStyle, textAlign = TextAlign.Center)
    }
  }
}

internal suspend fun loadIcon(url: String?, allowInsecure: Boolean): ImageBitmap? =
  if (url == null) null else withContext(Dispatchers.IO) { IconLoader.load(url, allowInsecure) }?.asImageBitmap()

@Composable
internal fun rememberIcon(url: String?, allowInsecure: Boolean): ImageBitmap? {
  val bitmap by
    produceState<ImageBitmap?>(IconLoader.cached(url)?.asImageBitmap(), url) {
      if (url != null && value == null) value = loadIcon(url, allowInsecure)
    }
  return bitmap
}
