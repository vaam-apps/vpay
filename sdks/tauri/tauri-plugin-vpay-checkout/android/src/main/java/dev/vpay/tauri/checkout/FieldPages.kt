@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package dev.vpay.tauri.checkout

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private val FieldText =
  TextStyle(
    fontSize = 22.sp,
    fontWeight = FontWeight.Medium,
    letterSpacing = 0.5.sp,
    fontFeatureSettings = "tnum",
  )
private val Placeholder = TextStyle(fontSize = 17.sp)

private fun keyboardFor(kind: String): KeyboardType =
  when (kind) {
    "phone" -> KeyboardType.Phone
    "card_number", "expiry", "cvc" -> KeyboardType.Number
    "email" -> KeyboardType.Email
    else -> KeyboardType.Text
  }

/**
 * What the keyboard may type; the core reads the rest. Digits and the few
 * separators a number is pasted with, so a paste of "+237 6 70 12 34 00" is
 * handed over whole and the core drops the code.
 */
private fun filteredFor(kind: String, text: String, max: Int): String =
  when (kind) {
    "phone" -> text.filter { it.isDigit() || it in " +-.()" }
    "card_number" -> text.filter { it.isDigit() || it == ' ' || it == '-' }
    "expiry", "cvc" -> text.filter { it.isDigit() }.take(max)
    else -> text
  }.take(64)

@Composable
internal fun FieldPageUi(v: SheetView.FieldPage, actions: SheetActions) {
  BackHandler { if (v.back) actions.back() else actions.cancel() }
  PageFrame(
    chrome = v.chrome,
    back = v.back,
    onBack = actions::back,
    onClose = actions::cancel,
    closeLabel = v.chrome.closeLabel,
    // A field page does not scroll away from its keyboard: Continue sits at one height.
    bottom = { PrimaryButton(v.nextLabel, actions::next) },
  ) {
    Heading(v.title, v.support)
    // On a short phone the page scrolls: when the keyboard comes up the field is
    // brought back into view, so it is never the thing that is lost.
    val toField = remember { BringIntoViewRequester() }
    val keyboardUp = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    LaunchedEffect(v.key, keyboardUp) { toField.bringIntoView() }
    Column(
      Modifier.padding(top = 24.dp).bringIntoViewRequester(toField),
      verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
      when (val input = v.field.input) {
        is InputSpec.Cells -> CellsInput(v, input, actions)
        else -> TextInput(v, actions)
      }
      FieldFoot(v.field)
    }
  }
}

/** The line under the input: the problem when there is one, else the helper with its check. */
@Composable
private fun FieldFoot(f: FieldSpec) {
  val scheme = MaterialTheme.colorScheme
  val error = f.error
  val helper = f.helper
  when {
    error != null ->
      Text(error, style = TextStyle(fontSize = 13.sp, lineHeight = 18.sp), color = scheme.error)
    helper != null ->
      Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        if (helper.ok) Glyph("check", 16.dp, scheme.primary, 2.6f)
        Text(helper.text, style = TextStyle(fontSize = 13.sp, lineHeight = 18.sp), color = scheme.onSurfaceVariant)
      }
  }
}

/** One 64dp field: the phone number with its country button, the card number with its brand, or a plain box. */
@Composable
private fun TextInput(v: SheetView.FieldPage, actions: SheetActions) {
  val scheme = MaterialTheme.colorScheme
  val f = v.field
  var text by remember(v.key) { mutableStateOf(TextFieldValue(f.value, TextRange(f.value.length))) }
  // The core's answer is the field's text: grouped as it is typed, whatever was typed.
  LaunchedEffect(f.value) {
    if (text.text != f.value) text = TextFieldValue(f.value, TextRange(f.value.length))
  }
  val focus = remember { FocusRequester() }
  LaunchedEffect(v.key) { focus.requestFocus() }
  val shape = RoundedCornerShape(16.dp)
  Row(
    Modifier
      .fillMaxWidth()
      .height(64.dp)
      .clip(shape)
      .background(scheme.surfaceContainerHigh)
      .border(2.dp, scheme.primary, shape)
      .padding(start = 8.dp, end = 16.dp),
    verticalAlignment = Alignment.CenterVertically,
    horizontalArrangement = Arrangement.spacedBy(12.dp),
  ) {
    when (val input = f.input) {
      is InputSpec.Phone -> CountryButton(input, actions)
      is InputSpec.Card ->
        Box(Modifier.padding(start = 8.dp)) { Glyph("card", 24.dp, scheme.onSurfaceVariant) }
      else -> Spacer(Modifier.width(8.dp))
    }
    BasicTextField(
      value = text,
      onValueChange = { next ->
        val cleaned = filteredFor(f.kind, next.text, f.maxLen)
        text = next.copy(text = cleaned)
        actions.setField(cleaned)
      },
      modifier = Modifier.weight(1f).focusRequester(focus).semantics { contentDescription = f.label },
      textStyle = FieldText.copy(color = scheme.onSurface),
      singleLine = true,
      cursorBrush = SolidColor(scheme.primary),
      keyboardOptions = KeyboardOptions(keyboardType = keyboardFor(f.kind), imeAction = ImeAction.Next),
      keyboardActions = KeyboardActions(onNext = { actions.next() }),
      decorationBox = { inner ->
        Box(contentAlignment = Alignment.CenterStart) {
          if (text.text.isEmpty() && f.hint.isNotEmpty()) {
            Text(f.hint, style = Placeholder, color = scheme.onSurfaceVariant)
          }
          inner()
        }
      },
    )
    (f.input as? InputSpec.Card)?.brandMark?.let {
      Text(
        it,
        style =
          TextStyle(
            fontSize = 15.sp,
            fontWeight = FontWeight.ExtraBold,
            fontStyle = FontStyle.Italic,
            letterSpacing = 0.5.sp,
          ),
        color = scheme.onSurface,
      )
    }
  }
}

/** The flag, the calling code and an arrow: it opens the country page when there is more than one. */
@Composable
private fun CountryButton(input: InputSpec.Phone, actions: SheetActions) {
  val scheme = MaterialTheme.colorScheme
  Row(
    Modifier
      .height(48.dp)
      .clip(RoundedCornerShape(12.dp))
      .background(scheme.surfaceContainerHighest)
      .then(
        if (input.canChoose) {
          Modifier.clickable(role = Role.Button, onClick = actions::openCountries)
        } else {
          Modifier
        },
      )
      .semantics { contentDescription = input.buttonLabel }
      .padding(start = 10.dp, end = if (input.canChoose) 8.dp else 12.dp),
    verticalAlignment = Alignment.CenterVertically,
    horizontalArrangement = Arrangement.spacedBy(8.dp),
  ) {
    FlagUi(input.flag)
    Text(input.dial, style = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.Medium))
    // One country on offer: nothing to open, so no arrow that promises it.
    if (input.canChoose) Glyph("down", 20.dp, scheme.onSurface)
  }
}

/** The expiry's two cells or the security code's one masked cell per digit, over a hidden input. */
@Composable
private fun CellsInput(v: SheetView.FieldPage, input: InputSpec.Cells, actions: SheetActions) {
  val scheme = MaterialTheme.colorScheme
  val f = v.field
  val visible = if (input.masked) "" else input.cells.joinToString("") { it.text }
  var text by remember(v.key) { mutableStateOf(visible) }
  val focus = remember { FocusRequester() }
  LaunchedEffect(v.key) { focus.requestFocus() }
  val width: Dp = if (f.kind == "expiry") 72.dp else 56.dp
  // The real input is invisible: the cells are what is drawn, and a tap on them opens the keyboard.
  BasicTextField(
    value = text,
    onValueChange = { next ->
      val cleaned = filteredFor(f.kind, next, f.maxLen)
      text = cleaned
      actions.setField(cleaned)
    },
    modifier = Modifier.size(1.dp).alpha(0f).focusRequester(focus),
    singleLine = true,
    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Next),
    keyboardActions = KeyboardActions(onNext = { actions.next() }),
  )
  Row(
    Modifier
      .clickable(role = Role.Button) { focus.requestFocus() }
      .semantics { contentDescription = f.label },
    verticalAlignment = Alignment.CenterVertically,
    horizontalArrangement = Arrangement.spacedBy(8.dp),
  ) {
    input.cells.forEachIndexed { i, cell ->
      if (i > 0 && input.separator != null) {
        Text(input.separator, style = TextStyle(fontSize = 24.sp), color = scheme.onSurfaceVariant)
      }
      val shape = RoundedCornerShape(14.dp)
      Box(
        Modifier
          .size(width, 56.dp)
          .clip(shape)
          .background(scheme.surfaceContainerHigh)
          .then(if (cell.active) Modifier.border(2.dp, scheme.primary, shape) else Modifier),
        contentAlignment = Alignment.Center,
      ) {
        Text(cell.text, style = FieldText.copy(letterSpacing = 2.sp), color = scheme.onSurface)
      }
    }
  }
}

// --- the country page --------------------------------------------------------------------

@Composable
internal fun CountryPageUi(v: SheetView.Country, actions: SheetActions) {
  BackHandler { actions.back() }
  val scheme = MaterialTheme.colorScheme
  var query by remember(v.key) { mutableStateOf(v.query) }
  PageFrame(
    chrome = v.chrome,
    back = true,
    onBack = actions::back,
    onClose = actions::cancel,
    closeLabel = v.chrome.closeLabel,
  ) {
    Heading(v.title, v.support)
    val shape = RoundedCornerShape(16.dp)
    Row(
      Modifier
        .padding(top = 20.dp)
        .fillMaxWidth()
        .height(64.dp)
        .clip(shape)
        .background(scheme.surfaceContainerHigh)
        .padding(start = 16.dp, end = 16.dp),
      verticalAlignment = Alignment.CenterVertically,
      horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
      Glyph("search", 22.dp, scheme.onSurfaceVariant)
      BasicTextField(
        value = query,
        onValueChange = {
          query = it
          actions.searchCountries(it)
        },
        modifier = Modifier.weight(1f).semantics { contentDescription = v.searchLabel },
        textStyle = TextStyle(fontSize = 17.sp, color = scheme.onSurface),
        singleLine = true,
        cursorBrush = SolidColor(scheme.primary),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        decorationBox = { inner ->
          Box(contentAlignment = Alignment.CenterStart) {
            if (query.isEmpty()) Text(v.searchLabel, style = Placeholder, color = scheme.onSurfaceVariant)
            inner()
          }
        },
      )
    }
    Column(
      Modifier.padding(top = 16.dp).fillMaxWidth(),
      verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
      v.countries.forEachIndexed { i, c ->
        val top = if (i == 0) 24.dp else 6.dp
        val bottom = if (i == v.countries.size - 1) 24.dp else 6.dp
        Row(
          Modifier
            .fillMaxWidth()
            .height(64.dp)
            .clip(RoundedCornerShape(topStart = top, topEnd = top, bottomStart = bottom, bottomEnd = bottom))
            .background(scheme.surfaceContainer)
            .clickable(role = Role.RadioButton) { actions.pickCountry(c.region) }
            .padding(horizontal = 16.dp, vertical = 10.dp),
          verticalAlignment = Alignment.CenterVertically,
          horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
          Box(
            Modifier.size(44.dp).clip(RoundedCornerShape(14.dp)).background(scheme.surfaceContainerHigh),
            contentAlignment = Alignment.Center,
          ) {
            FlagUi(c.flag)
          }
          Text(
            c.name,
            style = TextStyle(fontSize = 17.sp, fontWeight = FontWeight.Medium),
            modifier = Modifier.weight(1f),
          )
          Text(
            c.dial,
            style = TextStyle(fontSize = 15.sp, fontFeatureSettings = "tnum"),
            color = scheme.onSurfaceVariant,
          )
          if (c.selected) Glyph("check", 22.dp, scheme.primary, 2.4f)
        }
      }
      v.noneText?.let { Text(it, style = SupportStyle, color = scheme.onSurfaceVariant) }
    }
  }
}
