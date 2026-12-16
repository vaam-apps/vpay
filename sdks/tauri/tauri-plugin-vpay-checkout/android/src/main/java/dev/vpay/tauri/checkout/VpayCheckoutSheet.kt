package dev.vpay.tauri.checkout

import android.app.Activity
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.text.InputType
import android.util.Base64
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.TextView
import app.tauri.plugin.Channel
import app.tauri.plugin.JSObject
import com.google.android.material.bottomsheet.BottomSheetBehavior
import com.google.android.material.bottomsheet.BottomSheetDialog
import org.json.JSONObject

/**
 * The native checkout sheet. It draws what the Rust core hands it and forwards
 * taps; it validates nothing, calls no API and owns no wording (every string,
 * the accent colour and the logo arrive in the view). D6: it logs nothing, so
 * no phone number or secret can reach logcat from here.
 *
 * One `BottomSheetDialog`, rebuilt for each view. Close, Back, a tap outside and
 * a swipe down all end in one `close` input, sent once.
 */
internal class VpayCheckoutSheet(
  private val activity: Activity,
  private val fullScreen: Boolean,
  private val onInput: Channel,
  private val onClosed: () -> Unit,
) {
  private val dialog = BottomSheetDialog(activity)
  private val scroll = ScrollView(activity)
  private var finished = false
  private var closeSent = false

  init {
    scroll.isFillViewport = true
    dialog.setContentView(scroll)
    dialog.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
    dialog.setOnShowListener {
      val frame = dialog.findViewById<View>(com.google.android.material.R.id.design_bottom_sheet)
      if (frame != null) {
        val behavior = BottomSheetBehavior.from(frame)
        behavior.skipCollapsed = true
        behavior.state = BottomSheetBehavior.STATE_EXPANDED
        if (fullScreen) {
          frame.layoutParams = frame.layoutParams.apply { height = ViewGroup.LayoutParams.MATCH_PARENT }
        }
      }
    }
    // Back, outside tap and swipe all dismiss; none of them is an outcome.
    dialog.setOnDismissListener {
      if (!finished) sendClose()
      onClosed()
    }
  }

  fun show() {
    dialog.show()
  }

  fun dismissNow() {
    finished = true
    if (dialog.isShowing) dialog.dismiss()
  }

  fun render(view: JSObject) {
    if (!dialog.isShowing) return
    val content = LinearLayout(activity).apply {
      orientation = LinearLayout.VERTICAL
      setPadding(dp(24), dp(20), dp(24), dp(28))
    }
    when (view.optString("kind")) {
      "loading" -> loading(content, view.optString("text"))
      "confirming" -> loading(content, view.optString("text"))
      "ready" -> ready(content, view)
      "waiting" -> waiting(content, view)
      "done" -> done(content, view)
      else -> return
    }
    scroll.removeAllViews()
    scroll.addView(content)
  }

  // --- views ---------------------------------------------------------------

  private fun loading(root: LinearLayout, text: String) {
    root.addView(ProgressBar(activity).apply { isIndeterminate = true }, centered())
    root.addView(label(text, 16f, false).apply { gravity = Gravity.CENTER })
  }

  private fun ready(root: LinearLayout, v: JSObject) {
    val accent = accentOf(v)
    logo(root, v)
    root.addView(label(v.optString("title"), 20f, true))
    root.addView(label(v.optString("amountText"), 28f, true).apply { setTextColor(accent) })
    optional(v, "description")?.let { root.addView(label(it, 15f, false)) }
    optional(v, "testModeText")?.let { root.addView(label(it, 13f, false).apply { setTextColor(Color.parseColor("#B26A00")) }) }

    val rails = v.optJSONArray("rails")
    var selected: String? = optional(v, "selectedRail")
    val noRails = rails == null || rails.length() == 0
    if (!noRails) {
      root.addView(label(v.optString("legend"), 14f, true).apply { setPadding(0, dp(16), 0, dp(4)) })
      val group = RadioGroup(activity).apply { orientation = RadioGroup.VERTICAL }
      for (i in 0 until rails!!.length()) {
        val rail = rails.getJSONObject(i)
        val code = rail.optString("code")
        val button = RadioButton(activity).apply {
          id = View.generateViewId()
          text = rail.optString("label")
          minimumHeight = dp(48)
          isChecked = code == selected
          buttonTintList = ColorStateList.valueOf(accent)
          setOnClickListener {
            selected = code
            send(JSObject().put("kind", "select").put("rail", code))
          }
        }
        group.addView(button)
      }
      root.addView(group)
    }
    val unsupported = v.optJSONArray("unsupported")
    if (unsupported != null) {
      for (i in 0 until unsupported.length()) {
        root.addView(label(unsupported.getJSONObject(i).optString("text"), 13f, false).apply { alpha = 0.7f })
      }
    }
    optional(v, "noneText")?.let { root.addView(label(it, 15f, false).apply { setTextColor(Color.parseColor("#B3261E")) }) }

    val phone = EditText(activity).apply {
      inputType = InputType.TYPE_CLASS_PHONE
      hint = v.optString("phoneHint")
      contentDescription = v.optString("phoneLabel")
      minimumHeight = dp(52)
      setText(optional(v, "phone") ?: "")
      isEnabled = !noRails
    }
    if (!noRails) {
      root.addView(label(v.optString("phoneLabel"), 14f, true).apply { setPadding(0, dp(16), 0, dp(4)) })
      val row = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
      row.addView(label(v.optString("phonePrefix"), 18f, true).apply { setPadding(0, 0, dp(8), 0) })
      row.addView(phone, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
      root.addView(row)
    }
    optional(v, "problem")?.let { root.addView(label(it, 13f, false).apply { setTextColor(Color.parseColor("#B3261E")) }) }

    var remember: CheckBox? = null
    val rememberView = v.optJSONObject("remember")
    if (rememberView != null && !noRails) {
      remember = CheckBox(activity).apply {
        text = rememberView.optString("label")
        isChecked = rememberView.optBoolean("checked")
        buttonTintList = ColorStateList.valueOf(accent)
      }
      root.addView(remember)
      root.addView(label(rememberView.optString("warning"), 12f, false).apply { alpha = 0.7f })
    }

    if (!noRails) {
      val pay = filledButton(v.optString("payLabel"), accent)
      pay.setOnClickListener {
        val rail = selected
        if (rail == null) {
          // The core answers a missing rail with its own wording.
          send(JSObject().put("kind", "submit").put("rail", "").put("phone", phone.text.toString()).put("remember", false))
        } else {
          send(
            JSObject().put("kind", "submit").put("rail", rail).put("phone", phone.text.toString())
              .put("remember", remember?.isChecked ?: false),
          )
        }
      }
      root.addView(pay, buttonParams(top = 20))
    }
    root.addView(textButton(v.optString("closeLabel"), accent) { dialog.dismiss() }, buttonParams(top = 4))
    optional(v, "supportText")?.let { root.addView(label(it, 12f, false).apply { alpha = 0.7f; gravity = Gravity.CENTER }) }
  }

  private fun waiting(root: LinearLayout, v: JSObject) {
    val accent = accentOf(v)
    root.addView(ProgressBar(activity).apply { isIndeterminate = true; indeterminateTintList = ColorStateList.valueOf(accent) }, centered())
    root.addView(label(v.optString("title"), 20f, true).apply { gravity = Gravity.CENTER })
    root.addView(label(v.optString("body"), 16f, false).apply { gravity = Gravity.CENTER })
    root.addView(label(v.optString("closingNote"), 13f, false).apply { gravity = Gravity.CENTER; alpha = 0.7f })
    root.addView(textButton(v.optString("closeLabel"), accent) { dialog.dismiss() }, buttonParams(top = 12))
  }

  private fun done(root: LinearLayout, v: JSObject) {
    finished = true
    val accent = accentOf(v)
    root.addView(label(v.optString("title"), 22f, true).apply { gravity = Gravity.CENTER })
    root.addView(label(v.optString("body"), 16f, false).apply { gravity = Gravity.CENTER })
    optional(v, "providerReason")?.let {
      root.addView(label(optional(v, "providerSaidLabel") ?: "", 12f, true).apply { setPadding(0, dp(12), 0, 0) })
      root.addView(label(it, 14f, false))
    }
    optional(v, "supportText")?.let { root.addView(label(it, 12f, false).apply { alpha = 0.7f; gravity = Gravity.CENTER }) }
    root.addView(filledButton(v.optString("doneLabel"), accent).apply { setOnClickListener { dialog.dismiss() } }, buttonParams(top = 20))
  }

  // --- small helpers -------------------------------------------------------

  private fun send(input: JSObject) {
    onInput.send(input)
  }

  private fun sendClose() {
    if (closeSent) return
    closeSent = true
    onInput.send(JSObject().put("kind", "close"))
  }

  private fun optional(v: JSONObject, key: String): String? =
    if (v.has(key) && !v.isNull(key)) v.optString(key).takeIf { it.isNotEmpty() } else null

  private fun accentOf(v: JSONObject): Int =
    try {
      Color.parseColor(optional(v, "accent") ?: "#1F6FEB")
    } catch (_: IllegalArgumentException) {
      Color.parseColor("#1F6FEB")
    }

  private fun logo(root: LinearLayout, v: JSONObject) {
    val encoded = optional(v, "logoBase64") ?: return
    try {
      val bytes = Base64.decode(encoded, Base64.DEFAULT)
      val bitmap = android.graphics.BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return
      root.addView(
        ImageView(activity).apply {
          setImageBitmap(bitmap)
          adjustViewBounds = true
          contentDescription = ""
        },
        LinearLayout.LayoutParams(dp(120), dp(48)).apply { bottomMargin = dp(12) },
      )
    } catch (_: IllegalArgumentException) {
      // An undecodable logo is simply not drawn.
    }
  }

  private fun label(text: String, sp: Float, bold: Boolean) =
    TextView(activity).apply {
      this.text = text
      setTextSize(TypedValue.COMPLEX_UNIT_SP, sp)
      if (bold) setTypeface(typeface, android.graphics.Typeface.BOLD)
      setPadding(0, dp(4), 0, dp(4))
    }

  private fun filledButton(text: String, color: Int) =
    Button(activity).apply {
      this.text = text
      isAllCaps = false
      minimumHeight = dp(52)
      setTextColor(Color.WHITE)
      background = GradientDrawable().apply { setColor(color); cornerRadius = dp(16).toFloat() }
    }

  private fun textButton(text: String, color: Int, onClick: () -> Unit) =
    Button(activity).apply {
      this.text = text
      isAllCaps = false
      minimumHeight = dp(52)
      setTextColor(color)
      background = null
      setOnClickListener { onClick() }
    }

  private fun centered() =
    LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
      gravity = Gravity.CENTER_HORIZONTAL
      topMargin = dp(16)
      bottomMargin = dp(12)
    }

  private fun buttonParams(top: Int) =
    LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply {
      topMargin = dp(top)
    }

  private fun dp(value: Int): Int = (value * activity.resources.displayMetrics.density).toInt()
}
