package dev.vpay.tauri.checkout

import org.json.JSONObject

/**
 * What the Rust core hands the sheet, one value per page. Parsed once from the
 * view's JSON; nothing here validates, words or decides. Every string is
 * already in the payer's language.
 */
internal data class MethodItem(
  val code: String,
  val label: String,
  val iconUrl: String?,
  val kind: String,
)

internal data class Chrome(
  val title: String,
  val amountText: String,
  val description: String?,
  val testModeText: String?,
  val supportText: String?,
  val accent: String?,
  val logoBase64: String?,
)

internal data class RememberItem(val label: String, val warning: String, val checked: Boolean)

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
    val legend: String,
    val methods: List<MethodItem>,
    val unsupported: List<String>,
    val noneText: String?,
    val closeLabel: String,
  ) : SheetView {
    override val key = "choose"
    override val order = 1
  }

  data class FieldPage(
    val chrome: Chrome,
    val method: MethodItem,
    val index: Int,
    val total: Int,
    val stepText: String,
    val kind: String,
    val label: String,
    val hint: String,
    val prefix: String?,
    val value: String,
    val error: String?,
    val remember: RememberItem?,
    val nextLabel: String,
    val backLabel: String,
    val cancelLabel: String,
  ) : SheetView {
    override val key = "field:${method.code}:$index"
    override val order = 1 + index
  }

  data class Review(
    val chrome: Chrome,
    val method: MethodItem,
    val title: String,
    val lines: List<Pair<String, String>>,
    val problem: String?,
    val payLabel: String,
    val backLabel: String,
    val cancelLabel: String,
  ) : SheetView {
    override val key = "review"
    override val order = 100
  }

  data class Confirming(val text: String) : SheetView {
    override val key = "confirming"
    override val order = 200
  }

  data class Waiting(
    val title: String,
    val body: String,
    val closingNote: String,
    val cancelLabel: String,
  ) : SheetView {
    override val key = "waiting"
    override val order = 201
  }

  data class Done(
    /** `succeeded`, `failed`, `canceled`, `timedOut`, `dismissed` or `unavailable`. */
    val status: String,
    val title: String,
    val body: String,
    val providerSaidLabel: String?,
    val providerReason: String?,
    val supportText: String?,
    val doneLabel: String,
    val autoClose: Boolean,
  ) : SheetView {
    override val key = "done"
    override val order = 300
  }
}

private fun JSONObject.str(key: String): String? =
  if (has(key) && !isNull(key)) optString(key).takeIf { it.isNotEmpty() } else null

private fun JSONObject.text(key: String): String = optString(key, "")

private fun chromeOf(o: JSONObject) =
  Chrome(
    title = o.text("title"),
    amountText = o.text("amountText"),
    description = o.str("description"),
    testModeText = o.str("testModeText"),
    supportText = o.str("supportText"),
    accent = o.str("accent"),
    logoBase64 = o.str("logoBase64"),
  )

private fun methodOf(o: JSONObject) =
  MethodItem(o.text("code"), o.text("label"), o.str("iconUrl"), o.text("kind"))

private fun rememberOf(o: JSONObject?): RememberItem? =
  o?.let { RememberItem(it.text("label"), it.text("warning"), it.optBoolean("checked")) }

/** The accent the view carries, whatever page it is on. */
internal fun SheetView.accent(): String? =
  when (this) {
    is SheetView.Choose -> chrome.accent
    is SheetView.FieldPage -> chrome.accent
    is SheetView.Review -> chrome.accent
    else -> null
  }

/** `null` for a kind this sheet does not know: it is left undrawn, never guessed at. */
internal fun parseView(o: JSONObject): SheetView? =
  when (o.optString("kind")) {
    "loading" -> SheetView.Loading(o.text("text"))
    "confirming" -> SheetView.Confirming(o.text("text"))
    "chooseMethod" -> {
      val methods = o.optJSONArray("methods")
      val unsupported = o.optJSONArray("unsupported")
      SheetView.Choose(
        chrome = chromeOf(o),
        legend = o.text("legend"),
        methods = (0 until (methods?.length() ?: 0)).map { methodOf(methods!!.getJSONObject(it)) },
        unsupported =
          (0 until (unsupported?.length() ?: 0)).map { unsupported!!.getJSONObject(it).text("text") },
        noneText = o.str("noneText"),
        closeLabel = o.text("closeLabel"),
      )
    }
    "field" -> {
      val f = o.getJSONObject("field")
      SheetView.FieldPage(
        chrome = chromeOf(o),
        method = methodOf(o.getJSONObject("method")),
        index = o.optInt("index", 1),
        total = o.optInt("total", 1),
        stepText = o.text("stepText"),
        kind = f.text("kind"),
        label = f.text("label"),
        hint = f.text("hint"),
        prefix = f.str("prefix"),
        value = f.text("value"),
        error = f.str("error"),
        remember = rememberOf(o.optJSONObject("remember")),
        nextLabel = o.text("nextLabel"),
        backLabel = o.text("backLabel"),
        cancelLabel = o.text("cancelLabel"),
      )
    }
    "review" -> {
      val lines = o.optJSONArray("lines")
      SheetView.Review(
        chrome = chromeOf(o),
        method = methodOf(o.getJSONObject("method")),
        title = o.text("reviewTitle"),
        lines =
          (0 until (lines?.length() ?: 0)).map {
            val line = lines!!.getJSONObject(it)
            line.text("label") to line.text("value")
          },
        problem = o.str("problem"),
        payLabel = o.text("payLabel"),
        backLabel = o.text("backLabel"),
        cancelLabel = o.text("cancelLabel"),
      )
    }
    "waiting" ->
      SheetView.Waiting(
        o.text("title"),
        o.text("body"),
        o.text("closingNote"),
        o.text("cancelLabel"),
      )
    "done" ->
      SheetView.Done(
        status = o.text("status"),
        title = o.text("title"),
        body = o.text("body"),
        providerSaidLabel = o.str("providerSaidLabel"),
        providerReason = o.str("providerReason"),
        supportText = o.str("supportText"),
        doneLabel = o.text("doneLabel"),
        autoClose = o.optBoolean("autoClose"),
      )
    else -> null
  }
