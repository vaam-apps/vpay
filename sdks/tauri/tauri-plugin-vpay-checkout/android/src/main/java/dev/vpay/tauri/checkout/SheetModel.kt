package dev.vpay.tauri.checkout

import org.json.JSONArray
import org.json.JSONObject

/**
 * What the Rust core hands the sheet, one value per page. Parsed once from the
 * view's JSON; nothing here validates, formats, words or decides. Every string
 * is already in the payer's language and every number is already grouped.
 */

/** The 44dp tile at the start of a row: brand colours and letters, a glyph, an initial or the rail's icon. */
internal data class Tile(
  val glyph: String?,
  val text: String?,
  val background: String?,
  val foreground: String?,
  val iconUrl: String?,
)

internal data class MethodItem(
  val code: String,
  val label: String,
  val subtitle: String,
  val iconUrl: String?,
  val kind: String,
  val tile: Tile,
)

/** The order strip, shared by every page after the first read. */
internal data class Chrome(
  val merchant: String,
  val initial: String,
  val item: String?,
  val amountText: String,
  val accent: String?,
  val logoBase64: String?,
  val backLabel: String,
  val closeLabel: String,
)

internal sealed interface Trailing {
  data object None : Trailing

  data class Change(val label: String, val target: String) : Trailing

  data class Switch(val checked: Boolean, val hint: String) : Trailing
}

internal data class RowItem(
  val tile: Tile?,
  val label: String,
  val value: String,
  val trailing: Trailing,
)

internal data class Flag(
  val layout: String,
  val colors: List<String>,
  val weights: List<Int>,
  val star: Boolean,
)

internal data class CountryItem(
  val region: String,
  val name: String,
  val dial: String,
  val flag: Flag,
  val selected: Boolean,
)

internal data class Cell(val text: String, val active: Boolean)

/** How a field is drawn: the core decides what it holds. */
internal sealed interface InputSpec {
  data class Phone(
    val region: String,
    val dial: String,
    val flag: Flag,
    val canChoose: Boolean,
    val buttonLabel: String,
  ) : InputSpec

  data class Card(val brandMark: String?, val brandLabel: String?) : InputSpec

  data class Cells(val cells: List<Cell>, val separator: String?, val masked: Boolean) : InputSpec

  data object Text : InputSpec
}

internal data class Helper(val text: String, val ok: Boolean)

internal data class FieldSpec(
  val name: String,
  val kind: String,
  val label: String,
  val hint: String,
  val value: String,
  val maxLen: Int,
  val error: String?,
  val helper: Helper?,
  val input: InputSpec,
)

internal data class ActionItem(val label: String, val action: String)

internal data class StopDialog(
  val title: String,
  val body: String,
  val stopLabel: String,
  val keepLabel: String,
)

internal sealed interface SheetView {
  /** Identifies the page: a redraw of the same page keeps it, a new page changes it. */
  val key: String

  /** Where the page sits in the flow, so a transition knows forward from back. */
  val order: Int

  data class Loading(val text: String) : SheetView {
    override val key = "loading"
    override val order = 0
  }

  data class Choose(
    val chrome: Chrome,
    val title: String,
    val methods: List<MethodItem>,
    val unsupported: List<String>,
    val noneText: String?,
  ) : SheetView {
    override val key = "choose"
    override val order = 1
  }

  data class FieldPage(
    val chrome: Chrome,
    val back: Boolean,
    val method: MethodItem,
    val index: Int,
    val total: Int,
    val title: String,
    val support: String,
    val field: FieldSpec,
    val nextLabel: String,
  ) : SheetView {
    override val key = "field:${method.code}:$index"
    override val order = 1 + index
  }

  data class Country(
    val chrome: Chrome,
    val title: String,
    val support: String,
    val searchLabel: String,
    val query: String,
    val countries: List<CountryItem>,
    val noneText: String?,
  ) : SheetView {
    override val key = "country"
    override val order = 50
  }

  data class Review(
    val chrome: Chrome,
    val back: Boolean,
    val title: String,
    val rows: List<RowItem>,
    val problem: String?,
    val payLabel: String,
  ) : SheetView {
    override val key = "review"
    override val order = 100
  }

  data class Confirming(val text: String, val chrome: Chrome?) : SheetView {
    override val key = "confirming"
    override val order = 200
  }

  data class Waiting(
    val chrome: Chrome,
    val title: String,
    val support: String,
    val rows: List<RowItem>,
    val cancelLabel: String,
    val stop: StopDialog?,
    val secondsLeft: Long,
  ) : SheetView {
    override val key = "waiting"
    override val order = 201
  }

  data class BankCheck(
    val chrome: Chrome,
    val title: String,
    val support: String,
    val pageLabel: String,
    val cancelLabel: String,
  ) : SheetView {
    override val key = "bankCheck"
    override val order = 202
  }

  data class Done(
    /** `succeeded`, `failed`, `canceled`, `timedOut`, `dismissed` or `unavailable`. */
    val status: String,
    val chrome: Chrome?,
    val title: String,
    val body: String,
    val rows: List<RowItem>,
    val providerSaidLabel: String?,
    val providerReason: String?,
    val supportText: String?,
    val primary: ActionItem,
    val secondary: ActionItem?,
    val autoClose: Boolean,
    /** The core has said its last word: Done and Close close the sheet here. */
    val isFinal: Boolean,
  ) : SheetView {
    override val key = "done"
    override val order = 300
  }
}

private fun JSONObject.str(key: String): String? =
  if (has(key) && !isNull(key)) optString(key).takeIf { it.isNotEmpty() } else null

private fun JSONObject.text(key: String): String = if (isNull(key)) "" else optString(key, "")

private fun <T> JSONArray?.map(f: (JSONObject) -> T): List<T> =
  if (this == null) emptyList() else (0 until length()).map { f(getJSONObject(it)) }

private fun tileOf(o: JSONObject?): Tile? =
  o?.let {
    Tile(
      glyph = it.str("glyph"),
      text = it.str("text"),
      background = it.str("background"),
      foreground = it.str("foreground"),
      iconUrl = it.str("iconUrl"),
    )
  }

private fun chromeOf(o: JSONObject?): Chrome? =
  o?.let {
    Chrome(
      merchant = it.text("merchant"),
      initial = it.text("initial"),
      item = it.str("item"),
      amountText = it.text("amountText"),
      accent = it.str("accent"),
      logoBase64 = it.str("logoBase64"),
      backLabel = it.text("backLabel"),
      closeLabel = it.text("closeLabel"),
    )
  }

private fun methodOf(o: JSONObject) =
  MethodItem(
    code = o.text("code"),
    label = o.text("label"),
    subtitle = o.text("subtitle"),
    iconUrl = o.str("iconUrl"),
    kind = o.text("kind"),
    tile = tileOf(o.optJSONObject("tile")) ?: Tile(null, null, null, null, null),
  )

private fun flagOf(o: JSONObject): Flag {
  val colors = o.optJSONArray("colors")
  val weights = o.optJSONArray("weights")
  return Flag(
    layout = o.text("layout"),
    colors = (0 until (colors?.length() ?: 0)).map { colors!!.getString(it) },
    weights = (0 until (weights?.length() ?: 0)).map { weights!!.getInt(it) },
    star = o.optBoolean("star"),
  )
}

private fun rowOf(o: JSONObject): RowItem {
  val t = o.optJSONObject("trailing")
  val trailing =
    when (t?.optString("kind")) {
      "change" -> Trailing.Change(t.text("label"), t.text("target"))
      "switch" -> Trailing.Switch(t.optBoolean("checked"), t.text("hint"))
      else -> Trailing.None
    }
  return RowItem(tileOf(o.optJSONObject("tile")), o.text("label"), o.text("value"), trailing)
}

private fun inputOf(o: JSONObject): InputSpec =
  when (o.optString("style")) {
    "phone" ->
      InputSpec.Phone(
        region = o.text("region"),
        dial = o.text("dial"),
        flag = flagOf(o.getJSONObject("flag")),
        canChoose = o.optBoolean("canChoose"),
        buttonLabel = o.text("buttonLabel"),
      )
    "card" -> {
      val brand = o.optJSONObject("brand")
      InputSpec.Card(brand?.str("mark"), brand?.str("label"))
    }
    "cells" ->
      InputSpec.Cells(
        cells = o.optJSONArray("cells").map { Cell(it.text("text"), it.optBoolean("active")) },
        separator = o.str("separator"),
        masked = o.optBoolean("masked"),
      )
    else -> InputSpec.Text
  }

private fun fieldOf(o: JSONObject): FieldSpec {
  val h = o.optJSONObject("helper")
  return FieldSpec(
    name = o.text("name"),
    kind = o.text("kind"),
    label = o.text("label"),
    hint = o.text("hint"),
    value = o.text("value"),
    maxLen = o.optInt("maxLen", 64),
    error = o.str("error"),
    helper = h?.let { Helper(it.text("text"), it.optBoolean("ok")) },
    input = inputOf(o.getJSONObject("input")),
  )
}

private fun actionOf(o: JSONObject?): ActionItem? = o?.let { ActionItem(it.text("label"), it.text("action")) }

/** The accent the view carries, whatever page it is on. */
internal fun SheetView.accent(): String? =
  when (this) {
    is SheetView.Choose -> chrome.accent
    is SheetView.FieldPage -> chrome.accent
    is SheetView.Country -> chrome.accent
    is SheetView.Review -> chrome.accent
    is SheetView.Confirming -> chrome?.accent
    is SheetView.Waiting -> chrome.accent
    is SheetView.BankCheck -> chrome.accent
    is SheetView.Done -> chrome?.accent
    else -> null
  }

/** `null` for a kind this sheet does not know: it is left undrawn, never guessed at. */
internal fun parseView(o: JSONObject): SheetView? {
  val chrome = chromeOf(o.optJSONObject("chrome"))
  return when (o.optString("kind")) {
    "loading" -> SheetView.Loading(o.text("text"))
    "confirming" -> SheetView.Confirming(o.text("text"), chrome)
    "chooseMethod" ->
      SheetView.Choose(
        chrome = chrome ?: return null,
        title = o.text("title"),
        methods = o.optJSONArray("methods").map(::methodOf),
        unsupported = o.optJSONArray("unsupported").map { it.text("text") },
        noneText = o.str("noneText"),
      )
    "field" ->
      SheetView.FieldPage(
        chrome = chrome ?: return null,
        back = o.optBoolean("back"),
        method = methodOf(o.getJSONObject("method")),
        index = o.optInt("index", 1),
        total = o.optInt("total", 1),
        title = o.text("title"),
        support = o.text("support"),
        field = fieldOf(o.getJSONObject("field")),
        nextLabel = o.text("nextLabel"),
      )
    "country" ->
      SheetView.Country(
        chrome = chrome ?: return null,
        title = o.text("title"),
        support = o.text("support"),
        searchLabel = o.text("searchLabel"),
        query = o.text("query"),
        countries =
          o.optJSONArray("countries").map {
            CountryItem(
              it.text("region"),
              it.text("name"),
              it.text("dial"),
              flagOf(it.getJSONObject("flag")),
              it.optBoolean("selected"),
            )
          },
        noneText = o.str("noneText"),
      )
    "review" ->
      SheetView.Review(
        chrome = chrome ?: return null,
        back = o.optBoolean("back"),
        title = o.text("title"),
        rows = o.optJSONArray("rows").map(::rowOf),
        problem = o.str("problem"),
        payLabel = o.text("payLabel"),
      )
    "waiting" -> {
      val stop = o.optJSONObject("stop")
      SheetView.Waiting(
        chrome = chrome ?: return null,
        title = o.text("title"),
        support = o.text("support"),
        rows = o.optJSONArray("rows").map(::rowOf),
        cancelLabel = o.text("cancelLabel"),
        stop =
          stop?.let {
            StopDialog(it.text("title"), it.text("body"), it.text("stopLabel"), it.text("keepLabel"))
          },
        secondsLeft = o.optLong("secondsLeft"),
      )
    }
    "bankCheck" ->
      SheetView.BankCheck(
        chrome = chrome ?: return null,
        title = o.text("title"),
        support = o.text("support"),
        pageLabel = o.text("pageLabel"),
        cancelLabel = o.text("cancelLabel"),
      )
    "done" ->
      SheetView.Done(
        status = o.text("status"),
        chrome = chrome,
        title = o.text("title"),
        body = o.text("body"),
        rows = o.optJSONArray("rows").map(::rowOf),
        providerSaidLabel = o.str("providerSaidLabel"),
        providerReason = o.str("providerReason"),
        supportText = o.str("supportText"),
        primary = actionOf(o.optJSONObject("primary")) ?: ActionItem("", "done"),
        secondary = actionOf(o.optJSONObject("secondary")),
        autoClose = o.optBoolean("autoClose"),
        isFinal = o.optBoolean("isFinal", true),
      )
    else -> null
  }
}
