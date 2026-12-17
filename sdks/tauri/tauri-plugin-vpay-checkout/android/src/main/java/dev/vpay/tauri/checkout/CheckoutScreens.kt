@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package dev.vpay.tauri.checkout

import androidx.activity.compose.BackHandler
import android.webkit.WebView
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.sqrt

// --- the segmented list: 2dp gaps, 24dp outer radii, 6dp inner ------------------

private fun segmentShape(index: Int, count: Int): Shape {
  val top = if (index == 0) 24.dp else 6.dp
  val bottom = if (index == count - 1) 24.dp else 6.dp
  return RoundedCornerShape(topStart = top, topEnd = top, bottomStart = bottom, bottomEnd = bottom)
}

@Composable
private fun Segments(modifier: Modifier = Modifier, content: @Composable (shape: (Int) -> Shape) -> Unit, count: Int) {
  Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(2.dp)) {
    content { segmentShape(it, count) }
  }
}

/** One segment: a tile, a line over a line, and what trails. */
@Composable
private fun Segment(
  shape: Shape,
  tile: @Composable (() -> Unit)?,
  primary: String,
  secondary: String?,
  primaryStyle: TextStyle,
  secondaryStyle: TextStyle,
  primaryColor: Color,
  secondaryColor: Color,
  onClick: (() -> Unit)? = null,
  toggle: ((Boolean) -> Unit)? = null,
  checked: Boolean = false,
  minHeight: androidx.compose.ui.unit.Dp = 72.dp,
  trailing: (@Composable () -> Unit)? = null,
) {
  val scheme = MaterialTheme.colorScheme
  Row(
    Modifier
      .fillMaxWidth()
      .defaultMinSize(minHeight = minHeight)
      .clip(shape)
      .background(scheme.surfaceContainer)
      .then(
        when {
          toggle != null -> Modifier.toggleable(checked, role = Role.Switch, onValueChange = toggle)
          onClick != null -> Modifier.clickable(role = Role.Button, onClick = onClick)
          else -> Modifier
        },
      )
      .padding(horizontal = 16.dp, vertical = 12.dp),
    verticalAlignment = Alignment.CenterVertically,
    horizontalArrangement = Arrangement.spacedBy(16.dp),
  ) {
    tile?.invoke()
    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
      Text(primary, style = primaryStyle, color = primaryColor)
      if (secondary != null) Text(secondary, style = secondaryStyle, color = secondaryColor)
    }
    trailing?.invoke()
  }
}

/** The rows of a list: a small label over a value, with a tile and what trails. */
@Composable
internal fun RowList(rows: List<ListRow>, actions: SheetActions, allowInsecure: Boolean, modifier: Modifier = Modifier) {
  val scheme = MaterialTheme.colorScheme
  Segments(modifier, count = rows.size, content = { shape ->
    rows.forEachIndexed { i, row ->
      val trailing = row.trailing
      Segment(
        shape = shape(i),
        tile = row.tile?.let { t -> { TileUi(t, allowInsecure) } },
        primary = row.label,
        secondary = row.value,
        primaryStyle = RowLabelStyle,
        secondaryStyle = RowValueStyle,
        primaryColor = scheme.onSurfaceVariant,
        secondaryColor = scheme.onSurface,
        toggle = (trailing as? Trailing.Switch)?.let { sw -> { on -> actions.setRemember(on) } },
        checked = (trailing as? Trailing.Switch)?.checked ?: false,
        trailing = {
          when (trailing) {
            is Trailing.Change ->
              Text(
                trailing.label,
                color = scheme.primary,
                style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Medium),
                modifier =
                  Modifier
                    .clip(RoundedCornerShape(12.dp))
                    .clickable(role = Role.Button) { actions.change(trailing.target) }
                    .padding(horizontal = 4.dp, vertical = 12.dp),
              )
            is Trailing.Switch -> Switch(checked = trailing.checked, onCheckedChange = null)
            Trailing.None -> Unit
          }
        },
      )
    }
  })
}

// --- tiles and flags ------------------------------------------------------------------

@Composable
internal fun TileUi(t: TileView, allowInsecure: Boolean) {
  val scheme = MaterialTheme.colorScheme
  val icon = rememberIcon(t.iconUrl, allowInsecure)
  val shape = RoundedCornerShape(14.dp)
  if (icon != null) {
    Image(icon, contentDescription = null, modifier = Modifier.size(44.dp).clip(shape))
    return
  }
  val background = parseColor(t.background) ?: scheme.surfaceContainerHigh
  val foreground = parseColor(t.foreground) ?: scheme.onSurface
  Box(
    Modifier.size(44.dp).clip(shape).background(background),
    contentAlignment = Alignment.Center,
  ) {
    when {
      t.glyph != null -> Glyph(t.glyph, 22.dp, foreground)
      t.text != null -> {
        val brand = t.text.length > 1
        Text(
          t.text,
          color = foreground,
          style =
            if (brand && t.text.length <= 3) {
              TextStyle(fontSize = 12.sp, fontWeight = FontWeight.ExtraBold)
            } else if (brand) {
              TextStyle(fontSize = 11.sp, fontWeight = FontWeight.Bold)
            } else {
              TextStyle(fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
            },
        )
      }
    }
  }
}

/** A flag as the core describes it: bands, and a star when it has one. */
@Composable
internal fun FlagUi(flag: FlagView, width: androidx.compose.ui.unit.Dp = 28.dp, height: androidx.compose.ui.unit.Dp = 20.dp) {
  val colors = flag.colors.map { parseColor(it) ?: Color.Gray }
  val weights = flag.weights.map { it.toInt() }
  val total = weights.sum().coerceAtLeast(1).toFloat()
  Box(Modifier.size(width, height).clip(RoundedCornerShape(4.dp)), contentAlignment = Alignment.Center) {
    Canvas(Modifier.fillMaxSize()) {
      var at = 0f
      when (flag.layout) {
        Layout.Diagonal -> {
          // CSS's 135deg: bands across the diagonal, the line as long as the box needs.
          val half = (size.width + size.height) * 0.7071f / 2f
          val d = 0.7071f
          val c = Offset(size.width / 2f, size.height / 2f)
          val stops = mutableListOf<Pair<Float, Color>>()
          weights.forEachIndexed { i, w ->
            stops += at / total to colors[i]
            at += w
            stops += at / total to colors[i]
          }
          drawRect(
            Brush.linearGradient(
              colorStops = stops.toTypedArray(),
              start = Offset(c.x - d * half, c.y - d * half),
              end = Offset(c.x + d * half, c.y + d * half),
            ),
          )
        }
        else ->
          weights.forEachIndexed { i, w ->
            val share = w / total
            if (flag.layout == Layout.Rows) {
              drawRect(colors[i], Offset(0f, size.height * at / total), androidx.compose.ui.geometry.Size(size.width, size.height * share + 0.5f))
            } else {
              drawRect(colors[i], Offset(size.width * at / total, 0f), androidx.compose.ui.geometry.Size(size.width * share + 0.5f, size.height))
            }
            at += w
          }
      }
      drawRect(Color.White.copy(alpha = 0.12f), style = androidx.compose.ui.graphics.drawscope.Stroke(width = 1.dp.toPx()))
    }
    if (flag.star) Text("★", color = Color(0xFFFCD116), style = TextStyle(fontSize = 9.sp, lineHeight = 9.sp))
  }
}

// --- the pages --------------------------------------------------------------------------

@Composable
internal fun ChoosePage(v: Screen.ChooseMethod, actions: SheetActions, allowInsecure: Boolean) {
  BackHandler { actions.cancel() }
  val scheme = MaterialTheme.colorScheme
  PageFrame(
    chrome = v.chrome,
    back = false,
    onBack = actions::back,
    onClose = actions::cancel,
    closeLabel = v.chrome.closeLabel,
  ) {
    Heading(v.title)
    Spacer(Modifier.height(20.dp))
    Segments(count = v.methods.size, content = { shape ->
      v.methods.forEachIndexed { i, m ->
        Segment(
          shape = shape(i),
          tile = { TileUi(m.tile, allowInsecure) },
          primary = m.label,
          secondary = m.subtitle,
          primaryStyle = RowTitleStyle,
          secondaryStyle = RowSubtitleStyle,
          primaryColor = scheme.onSurface,
          secondaryColor = scheme.onSurfaceVariant,
          onClick = { actions.selectMethod(m.code) },
          trailing = { Glyph("chevron", 20.dp, scheme.onSurface) },
        )
      }
    })
    v.unsupported.forEach {
      Text(
        it.text,
        style = RowSubtitleStyle,
        color = scheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 12.dp),
      )
    }
    v.noneText?.let {
      Text(it, style = SupportStyle, color = scheme.error, modifier = Modifier.padding(top = 12.dp))
    }
  }
}

@Composable
internal fun ReviewPage(v: Screen.Review, actions: SheetActions, allowInsecure: Boolean) {
  BackHandler { if (v.back) actions.back() else actions.cancel() }
  val scheme = MaterialTheme.colorScheme
  PageFrame(
    chrome = v.chrome,
    back = v.back,
    onBack = actions::back,
    onClose = actions::cancel,
    closeLabel = v.chrome.closeLabel,
    bottom = { PrimaryButton(v.payLabel, actions::pay, glyph = "lock") },
  ) {
    Heading(v.title)
    Spacer(Modifier.height(20.dp))
    RowList(v.rows, actions, allowInsecure)
    v.problem?.let {
      Text(it, style = SupportStyle, color = scheme.error, modifier = Modifier.padding(top = 12.dp))
    }
  }
}

@Composable
internal fun WaitingPage(v: Screen.Waiting, actions: SheetActions, allowInsecure: Boolean) {
  // Back asks "Stop waiting?"; with the question open, it answers "Keep waiting".
  BackHandler { if (v.stop != null) actions.keepWaiting() else actions.cancel() }
  PageFrame(
    chrome = v.chrome,
    back = false,
    onBack = actions::back,
    onClose = actions::cancel,
    closeLabel = v.chrome.closeLabel,
    bottom = { SecondaryButton(v.cancelLabel, actions::cancel) },
  ) {
    Heading(v.title, v.support, status = "wait")
    Spacer(Modifier.height(20.dp))
    RowList(v.rows, actions, allowInsecure)
  }
}

@Composable
internal fun BankCheckPage(v: Screen.BankCheck, actions: SheetActions) {
  val scheme = MaterialTheme.colorScheme
  val gate = remember(v.challengeUrl, v.returnUrl, v.allowInsecure) { BankGate.of(v.challengeUrl, v.returnUrl, v.allowInsecure) }
  var web by remember { mutableStateOf<WebView?>(null) }
  var pageCanGoBack by remember { mutableStateOf(false) }
  var pageLoaded by remember { mutableStateOf(false) }
  // The origins the page visited: what it left in the cookie jar is cleared with it.
  val visited = remember { mutableSetOf<String>() }
  val latest = rememberUpdatedState(actions)
  DisposableEffect(Unit) { onDispose { forgetBankCookies(visited) } }
  // Back goes back in the bank's page first, and leaves the screen only at its start.
  BackHandler { val page = web; if (pageCanGoBack && page != null) page.goBack() else actions.cancel() }
  PageFrame(
    chrome = v.chrome,
    back = false,
    onBack = actions::back,
    onClose = actions::cancel,
    closeLabel = v.chrome.closeLabel,
    scroll = false,
    bottom = { SecondaryButton(v.cancelLabel, actions::cancel) },
  ) {
    Heading(v.title, v.support)
    Column(
      Modifier
        .padding(top = 20.dp)
        .fillMaxWidth()
        .weight(1f)
        .clip(RoundedCornerShape(24.dp))
        .background(scheme.surfaceContainer),
    ) {
      BankBar(v, onReload = { web?.reload() })
      Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.Center) {
        if (!pageLoaded) {
          Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
          ) {
            Spinner(32.dp, scheme.primary)
            Text(v.pageLabel, style = RowSubtitleStyle, color = scheme.onSurfaceVariant)
          }
        }
        if (gate != null) {
          AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { context ->
              val events =
                object : BankPageEvents {
                  override fun page(url: String) {
                    originOf(url)?.let { visited.add(it) }
                    latest.value.bankPage(url)
                  }

                  override fun returned() = latest.value.bankReturned()

                  override fun history(canGoBack: Boolean) {
                    pageCanGoBack = canGoBack
                  }

                  override fun loaded() {
                    pageLoaded = true
                  }
                }
              newBankWebView(context, gate, events).also {
                it.setBackgroundColor(android.graphics.Color.TRANSPARENT)
                web = it
              }
            },
            onRelease = {
              web = null
              it.destroy()
            },
          )
        }
      }
    }
    Text(
      v.note,
      style = RowLabelStyle,
      color = scheme.onSurfaceVariant,
      textAlign = TextAlign.Center,
      modifier = Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 16.dp),
    )
  }
}

/** `scheme://host` of a page, for the cookies it may have left. */
private fun originOf(url: String): String? {
  val uri = android.net.Uri.parse(url)
  val scheme = uri.scheme ?: return null
  val host = uri.host ?: return null
  return "$scheme://$host"
}

/** The bar over the page: a lock, the bank's host and path (from the core's view), and reload. */
@Composable
private fun BankBar(v: Screen.BankCheck, onReload: () -> Unit) {
  val scheme = MaterialTheme.colorScheme
  val at = v.location
  Row(
    Modifier
      .fillMaxWidth()
      .padding(8.dp)
      .clip(RoundedCornerShape(20.dp))
      .background(scheme.surfaceContainerHigh)
      .padding(start = 14.dp, end = 4.dp)
      .height(44.dp),
    verticalAlignment = Alignment.CenterVertically,
    horizontalArrangement = Arrangement.spacedBy(10.dp),
  ) {
    Glyph(if (at?.secure == false) "alert" else "lock", 16.dp, if (at?.secure == false) scheme.error else scheme.primary)
    Text(
      text =
        buildAnnotatedString {
          withStyle(SpanStyle(fontWeight = FontWeight.Medium, color = scheme.onSurface)) { append(at?.host.orEmpty()) }
          withStyle(SpanStyle(color = scheme.onSurfaceVariant)) { append(at?.path.orEmpty().takeIf { it != "/" }.orEmpty()) }
        },
      style = RowSubtitleStyle,
      maxLines = 1,
      overflow = TextOverflow.Ellipsis,
      modifier = Modifier.weight(1f),
    )
    Box(
      Modifier
        .size(36.dp)
        .clip(CircleShape)
        .clickable(role = Role.Button, onClick = onReload)
        .semantics { contentDescription = v.reloadLabel },
      contentAlignment = Alignment.Center,
    ) {
      Glyph("reload", 18.dp, scheme.onSurface)
    }
  }
}

@Composable
internal fun DonePage(v: Screen.Done, actions: SheetActions, allowInsecure: Boolean) {
  BackHandler { actions.leave() }
  val scheme = MaterialTheme.colorScheme
  val status =
    when (v.status) {
      "succeeded" -> "done"
      "canceled", "dismissed" -> "neutral"
      else -> "error"
    }
  val onPrimary: () -> Unit =
    when (v.primary.action) {
      "tryAgain" -> actions::tryAgain
      else -> actions::leave
    }
  PageFrame(
    chrome = v.chrome,
    back = false,
    onBack = actions::back,
    onClose = actions::leave,
    closeLabel = v.chrome?.closeLabel ?: "",
    bottom = {
      PrimaryButton(v.primary.label, onPrimary)
      v.secondary?.let { s ->
        SecondaryButton(s.label, if (s.action == "otherMethod") actions::otherMethod else actions::leave)
      }
    },
  ) {
    Heading(v.title, v.body, status = status)
    val rows = v.rows + listOfNotNull(
      v.providerReason?.let {
        ListRow(TileView(glyph = "help"), v.providerSaidLabel ?: "", it, Trailing.None)
      },
    )
    if (rows.isNotEmpty()) {
      Spacer(Modifier.height(20.dp))
      RowList(rows, actions, allowInsecure)
    }
    v.supportText?.let {
      Text(
        it,
        style = RowSubtitleStyle,
        color = scheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
        modifier = Modifier.fillMaxWidth().padding(top = 16.dp),
      )
    }
  }
}
