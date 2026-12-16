@file:OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)

package dev.vpay.tauri.checkout

import android.graphics.BitmapFactory
import android.util.Base64
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.WindowInsets as Insets
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Phone
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Shapes
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.union
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt

/** What the sheet is showing, observable by Compose. */
@Stable
internal class SheetUiState {
  var view: SheetView? by mutableStateOf(null)
  var visible: Boolean by mutableStateOf(false)
}

/** Everything a tap can do. Each maps to one input of the core, or closes the sheet. */
internal interface SheetActions {
  fun selectMethod(code: String)
  fun setField(value: String)
  fun setRemember(remember: Boolean)
  fun next()
  fun back()
  fun pay()
  fun cancel()

  /** After the result page: close the sheet, nothing more to tell the core. */
  fun dismiss()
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
    BoxWithConstraints(Modifier.fillMaxSize()) {
      val topInset = Insets.statusBars.asPaddingValues().calculateTopPadding()
      val maxSheetHeight = maxHeight - topInset - 12.dp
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
        modifier = Modifier.align(Alignment.BottomCenter).imePadding(),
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
                  Modifier.fillMaxWidth().widthIn(max = 640.dp).heightIn(max = maxSheetHeight)
                },
              )
              .offset { IntOffset(0, drag.roundToInt().coerceAtLeast(0)) }
              // A tap on the sheet is the sheet's, not the scrim's.
              .pointerInput(Unit) { detectTapGestures { } },
          shape =
            if (fullScreen) {
              RoundedCornerShape(0.dp)
            } else {
              RoundedCornerShape(topStart = 36.dp, topEnd = 36.dp)
            },
          color = MaterialTheme.colorScheme.surfaceContainerLow,
          contentColor = MaterialTheme.colorScheme.onSurface,
          tonalElevation = 3.dp,
        ) {
          Column(
            Modifier
              .then(if (fullScreen) Modifier.statusBarsPadding() else Modifier)
              .navigationBarsPadding(),
          ) {
            // The grab handle: dragging it down cancels, like a swipe on a sheet.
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
                      scope.launch {
                        Animatable(from).animateTo(0f) { drag = value }
                      }
                    },
                    onDragCancel = { drag = 0f },
                    onVerticalDrag = { _, dy -> drag = (drag + dy).coerceAtLeast(0f) },
                  )
                },
              contentAlignment = Alignment.Center,
            ) {
              Box(
                Modifier
                  .width(40.dp)
                  .height(5.dp)
                  .clip(CircleShape)
                  .background(MaterialTheme.colorScheme.outlineVariant),
              )
            }
            if (view != null) {
              Pages(view, actions, allowInsecure, motion)
            }
          }
        }
      }
    }
  }
}

@Composable
private fun Pages(
  view: SheetView,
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
    Box(Modifier.verticalScrollIfNeeded().padding(horizontal = 24.dp).padding(bottom = 20.dp)) {
      when (page) {
        is SheetView.Loading -> Busy(page.text, actions)
        is SheetView.Confirming -> Busy(page.text, actions, canLeave = false)
        is SheetView.Choose -> ChoosePage(page, actions, allowInsecure)
        is SheetView.FieldPage -> FieldPageUi(page, actions, allowInsecure)
        is SheetView.Review -> ReviewPage(page, actions, allowInsecure)
        is SheetView.Waiting -> WaitingPage(page, actions)
        is SheetView.Done -> DonePage(page, actions)
      }
    }
  }
}

@Composable
private fun Modifier.verticalScrollIfNeeded(): Modifier =
  this.fillMaxWidth().verticalScroll(rememberScrollState())

// --- shared pieces -------------------------------------------------------------

@Composable
private fun TopRow(
  method: MethodItem?,
  allowInsecure: Boolean,
  onBack: (() -> Unit)?,
  backLabel: String,
  onClose: () -> Unit,
  closeLabel: String,
) {
  Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
    if (onBack != null) {
      IconButton(onClick = onBack) {
        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = backLabel)
      }
    }
    if (method != null) {
      MethodIcon(method, 32.dp, allowInsecure)
      Spacer(Modifier.width(10.dp))
      Text(
        method.label,
        style = MaterialTheme.typography.titleMedium,
        modifier = Modifier.weight(1f),
        maxLines = 1,
      )
    } else {
      Spacer(Modifier.weight(1f))
    }
    IconButton(onClick = onClose) {
      Icon(Icons.Filled.Close, contentDescription = closeLabel)
    }
  }
}

@Composable
private fun MethodIcon(method: MethodItem, size: androidx.compose.ui.unit.Dp, allowInsecure: Boolean) {
  val url = method.iconUrl
  val bitmap by
    produceState<ImageBitmap?>(IconLoader.cached(url)?.asImageBitmap(), url) {
      if (url != null && value == null) {
        value = withContext(Dispatchers.IO) { IconLoader.load(url, allowInsecure) }?.asImageBitmap()
      }
    }
  val shape = RoundedCornerShape(size * 0.3f)
  val shown = bitmap
  if (shown != null) {
    Image(
      bitmap = shown,
      contentDescription = null,
      modifier = Modifier.size(size).clip(shape),
    )
  } else {
    // Until the PNG arrives, or when it cannot: the method's initial on a tonal square.
    Box(
      Modifier.size(size).clip(shape).background(MaterialTheme.colorScheme.secondaryContainer),
      contentAlignment = Alignment.Center,
    ) {
      Text(
        method.label.take(1).uppercase(),
        style = MaterialTheme.typography.titleMedium,
        color = MaterialTheme.colorScheme.onSecondaryContainer,
        fontWeight = FontWeight.Bold,
      )
    }
  }
}

@Composable
private fun LargeButton(
  text: String,
  onClick: () -> Unit,
  modifier: Modifier = Modifier,
  leading: (@Composable () -> Unit)? = null,
) {
  val size = ButtonDefaults.LargeContainerHeight
  Button(
    onClick = onClick,
    modifier = modifier.heightIn(min = size),
    shapes = ButtonDefaults.shapes(),
    contentPadding = ButtonDefaults.contentPaddingFor(size),
  ) {
    if (leading != null) {
      leading()
      Spacer(Modifier.width(ButtonDefaults.iconSpacingFor(size)))
    }
    Text(text, style = ButtonDefaults.textStyleFor(size))
  }
}

@Composable
private fun OutlinedLargeButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
  val size = ButtonDefaults.LargeContainerHeight
  OutlinedButton(
    onClick = onClick,
    modifier = modifier.heightIn(min = size),
    shapes = ButtonDefaults.shapes(),
    contentPadding = ButtonDefaults.contentPaddingFor(size),
  ) {
    Text(text, style = ButtonDefaults.textStyleFor(size))
  }
}

@Composable
private fun Heading(text: String, modifier: Modifier = Modifier) {
  Text(
    text,
    style = MaterialTheme.typography.headlineMedium,
    modifier = modifier.semantics { heading() },
  )
}

// --- pages ---------------------------------------------------------------------

@Composable
private fun Busy(text: String, actions: SheetActions, canLeave: Boolean = true) {
  // Back while a request is in flight does nothing: the answer is on its way.
  BackHandler { if (canLeave) actions.cancel() }
  Column(
    Modifier.fillMaxWidth().padding(vertical = 36.dp),
    horizontalAlignment = Alignment.CenterHorizontally,
  ) {
    LoadingIndicator(Modifier.size(72.dp))
    Spacer(Modifier.height(20.dp))
    Text(text, style = MaterialTheme.typography.bodyLarge, textAlign = TextAlign.Center)
  }
}

@Composable
private fun ChoosePage(v: SheetView.Choose, actions: SheetActions, allowInsecure: Boolean) {
  BackHandler { actions.back() }
  Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
      v.chrome.logoBase64?.let { LogoImage(it) }
      Spacer(Modifier.weight(1f))
      IconButton(onClick = actions::cancel) {
        Icon(Icons.Filled.Close, contentDescription = v.closeLabel)
      }
    }
    Text(v.chrome.title, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    Text(
      v.chrome.amountText,
      style = MaterialTheme.typography.displaySmall,
      color = MaterialTheme.colorScheme.primary,
      fontWeight = FontWeight.Bold,
    )
    v.chrome.description?.let {
      Text(it, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    v.chrome.testModeText?.let {
      Surface(shape = RoundedCornerShape(12.dp), color = MaterialTheme.colorScheme.tertiaryContainer) {
        Text(
          it,
          modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
          style = MaterialTheme.typography.labelLarge,
          color = MaterialTheme.colorScheme.onTertiaryContainer,
        )
      }
    }
    Spacer(Modifier.height(8.dp))
    Heading(v.legend, Modifier.padding(bottom = 4.dp))
    v.methods.forEach { MethodCard(it, actions, allowInsecure) }
    v.unsupported.forEach {
      Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    v.noneText?.let {
      Text(it, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.error)
    }
    v.chrome.supportText?.let {
      Text(
        it,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
        modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
      )
    }
  }
}

@Composable
private fun LogoImage(base64: String) {
  val image =
    remember(base64) {
      try {
        val bytes = Base64.decode(base64, Base64.DEFAULT)
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
      } catch (_: IllegalArgumentException) {
        // An undecodable logo is simply not drawn.
        null
      }
    }
  if (image != null) {
    Image(image, contentDescription = null, modifier = Modifier.height(40.dp).widthIn(max = 140.dp))
  }
}

@Composable
private fun MethodCard(m: MethodItem, actions: SheetActions, allowInsecure: Boolean) {
  Surface(
    onClick = { actions.selectMethod(m.code) },
    shape = RoundedCornerShape(28.dp),
    color = MaterialTheme.colorScheme.surfaceContainerHighest,
    modifier = Modifier.fillMaxWidth().heightIn(min = 88.dp),
  ) {
    Row(
      Modifier.padding(horizontal = 16.dp, vertical = 14.dp),
      verticalAlignment = Alignment.CenterVertically,
    ) {
      MethodIcon(m, 56.dp, allowInsecure)
      Spacer(Modifier.width(16.dp))
      Text(
        m.label,
        style = MaterialTheme.typography.titleLarge,
        modifier = Modifier.weight(1f),
      )
      Icon(
        Icons.AutoMirrored.Filled.KeyboardArrowRight,
        contentDescription = null,
        tint = MaterialTheme.colorScheme.onSurfaceVariant,
      )
    }
  }
}

private fun keyboardFor(kind: String): KeyboardType =
  when (kind) {
    "phone" -> KeyboardType.Phone
    "card_number", "expiry", "cvc" -> KeyboardType.Number
    "email" -> KeyboardType.Email
    else -> KeyboardType.Text
  }

/** Digits and the separators a card or a phone number is typed with; the core reads the rest. */
private fun filteredFor(kind: String, text: String): String =
  when (kind) {
    "phone" -> text.filter { it.isDigit() || it in " +-.()" }
    "card_number" -> text.filter { it.isDigit() || it == ' ' || it == '-' }
    "expiry" -> text.filter { it.isDigit() || it == '/' || it == ' ' }
    "cvc" -> text.filter { it.isDigit() }
    else -> text
  }.take(64)

@Composable
private fun FieldPageUi(v: SheetView.FieldPage, actions: SheetActions, allowInsecure: Boolean) {
  BackHandler { actions.back() }
  var text by remember(v.key) { mutableStateOf(TextFieldValue(v.value, TextRange(v.value.length))) }
  val focus = remember { FocusRequester() }
  LaunchedEffect(v.key) { focus.requestFocus() }
  val progress by animateFloatAsState(
    targetValue = v.index.toFloat() / v.total.coerceAtLeast(1),
    animationSpec = MaterialTheme.motionScheme.defaultEffectsSpec(),
    label = "step-progress",
  )
  Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
    TopRow(v.method, allowInsecure, actions::back, v.backLabel, actions::cancel, v.cancelLabel)
    if (v.total > 1) {
      Text(v.stepText, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
      LinearProgressIndicator(
        progress = { progress },
        modifier = Modifier.fillMaxWidth().height(6.dp).clip(CircleShape),
      )
    }
    Heading(v.label, Modifier.padding(top = 8.dp))
    OutlinedTextField(
      value = text,
      onValueChange = { next ->
        val cleaned = filteredFor(v.kind, next.text)
        text = next.copy(text = cleaned)
        actions.setField(cleaned)
      },
      modifier = Modifier.fillMaxWidth().focusRequester(focus),
      textStyle = MaterialTheme.typography.headlineSmall,
      singleLine = true,
      shape = RoundedCornerShape(20.dp),
      prefix = v.prefix?.let { { Text(it, style = MaterialTheme.typography.headlineSmall) } },
      placeholder = if (v.hint.isNotEmpty()) {
        { Text(v.hint, style = MaterialTheme.typography.headlineSmall) }
      } else {
        null
      },
      isError = v.error != null,
      supportingText = v.error?.let { { Text(it) } },
      keyboardOptions = KeyboardOptions(keyboardType = keyboardFor(v.kind), imeAction = ImeAction.Next),
      keyboardActions = KeyboardActions(onNext = { actions.next() }),
    )
    v.remember?.let { RememberRow(it, actions) }
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.padding(top = 8.dp)) {
      OutlinedLargeButton(v.backLabel, actions::back, Modifier.weight(1f))
      LargeButton(v.nextLabel, actions::next, Modifier.weight(2f))
    }
  }
}

@Composable
private fun RememberRow(r: RememberItem, actions: SheetActions) {
  var checked by remember(r) { mutableStateOf(r.checked) }
  Column {
    Row(verticalAlignment = Alignment.CenterVertically) {
      Checkbox(
        checked = checked,
        onCheckedChange = {
          checked = it
          actions.setRemember(it)
        },
      )
      Text(r.label, style = MaterialTheme.typography.bodyLarge)
    }
    Text(
      r.warning,
      style = MaterialTheme.typography.bodySmall,
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      modifier = Modifier.padding(start = 12.dp),
    )
  }
}

@Composable
private fun ReviewPage(v: SheetView.Review, actions: SheetActions, allowInsecure: Boolean) {
  BackHandler { actions.back() }
  Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
    TopRow(v.method, allowInsecure, actions::back, v.backLabel, actions::cancel, v.cancelLabel)
    Heading(v.title, Modifier.padding(top = 8.dp))
    Surface(
      shape = RoundedCornerShape(28.dp),
      color = MaterialTheme.colorScheme.surfaceContainerHighest,
      modifier = Modifier.fillMaxWidth(),
    ) {
      Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        v.lines.forEachIndexed { i, (label, value) ->
          Column {
            Text(label, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(
              value,
              style = if (i == 0) MaterialTheme.typography.headlineMedium else MaterialTheme.typography.titleLarge,
              color = if (i == 0) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
              fontWeight = if (i == 0) FontWeight.Bold else FontWeight.Normal,
            )
          }
        }
      }
    }
    v.problem?.let {
      Surface(shape = RoundedCornerShape(16.dp), color = MaterialTheme.colorScheme.errorContainer) {
        Text(
          it,
          modifier = Modifier.padding(14.dp).fillMaxWidth(),
          style = MaterialTheme.typography.bodyMedium,
          color = MaterialTheme.colorScheme.onErrorContainer,
        )
      }
    }
    LargeButton(
      v.payLabel,
      actions::pay,
      Modifier.fillMaxWidth().padding(top = 4.dp),
      leading = {
        Icon(Icons.Filled.Lock, contentDescription = null, modifier = Modifier.size(ButtonDefaults.iconSizeFor(ButtonDefaults.LargeContainerHeight)))
      },
    )
    TextButton(onClick = actions::back, modifier = Modifier.fillMaxWidth()) { Text(v.backLabel) }
  }
}

@Composable
private fun WaitingPage(v: SheetView.Waiting, actions: SheetActions) {
  BackHandler { actions.cancel() }
  Column(
    Modifier.fillMaxWidth().padding(top = 8.dp),
    horizontalAlignment = Alignment.CenterHorizontally,
    verticalArrangement = Arrangement.spacedBy(12.dp),
  ) {
    Box(
      Modifier.size(132.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primaryContainer),
      contentAlignment = Alignment.Center,
    ) {
      LoadingIndicator(Modifier.size(96.dp))
    }
    Heading(v.title, Modifier.padding(top = 8.dp))
    Text(v.body, style = MaterialTheme.typography.bodyLarge, textAlign = TextAlign.Center)
    Text(
      v.closingNote,
      style = MaterialTheme.typography.bodyMedium,
      color = MaterialTheme.colorScheme.onSurfaceVariant,
      textAlign = TextAlign.Center,
    )
    OutlinedLargeButton(v.cancelLabel, actions::cancel, Modifier.fillMaxWidth().padding(top = 8.dp))
  }
}

@Composable
private fun DonePage(v: SheetView.Done, actions: SheetActions) {
  BackHandler { actions.dismiss() }
  val ok = v.status == "succeeded"
  val neutral = v.status == "canceled" || v.status == "dismissed"
  val container =
    when {
      ok -> MaterialTheme.colorScheme.primaryContainer
      neutral -> MaterialTheme.colorScheme.surfaceVariant
      else -> MaterialTheme.colorScheme.errorContainer
    }
  val tint =
    when {
      ok -> MaterialTheme.colorScheme.onPrimaryContainer
      neutral -> MaterialTheme.colorScheme.onSurfaceVariant
      else -> MaterialTheme.colorScheme.onErrorContainer
    }
  // The icon springs in, so a result reads as an event and not a redraw.
  val pop = remember { Animatable(0.4f) }
  val popSpec = MaterialTheme.motionScheme.defaultSpatialSpec<Float>()
  LaunchedEffect(Unit) { pop.animateTo(1f, popSpec) }
  Column(
    Modifier.fillMaxWidth().padding(top = 8.dp),
    horizontalAlignment = Alignment.CenterHorizontally,
    verticalArrangement = Arrangement.spacedBy(12.dp),
  ) {
    Box(
      Modifier.size(112.dp).scale(pop.value).clip(CircleShape).background(container),
      contentAlignment = Alignment.Center,
    ) {
      Icon(
        imageVector =
          when {
            ok -> Icons.Filled.CheckCircle
            neutral -> Icons.Filled.Close
            else -> Icons.Filled.Warning
          },
        contentDescription = null,
        tint = tint,
        modifier = Modifier.size(64.dp),
      )
    }
    Heading(v.title, Modifier.padding(top = 8.dp))
    Text(v.body, style = MaterialTheme.typography.bodyLarge, textAlign = TextAlign.Center)
    v.providerReason?.let { reason ->
      Surface(
        shape = RoundedCornerShape(20.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHighest,
        modifier = Modifier.fillMaxWidth(),
      ) {
        Column(Modifier.padding(16.dp)) {
          v.providerSaidLabel?.let {
            Text(it, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
          }
          Text(reason, style = MaterialTheme.typography.bodyMedium)
        }
      }
    }
    v.supportText?.let {
      Text(
        it,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
      )
    }
    LargeButton(v.doneLabel, actions::dismiss, Modifier.fillMaxWidth().padding(top = 8.dp))
  }
}
