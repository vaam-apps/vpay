package dev.vpay.tauri.checkout

import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json

/**
 * What the Rust core hands the sheet is [Screen], one value per page, and the
 * taps it takes are [Input]. Both, and every type they name, are generated from
 * the Rust ones (`generated/WireTypes.kt`, written by `cargo xtask gen-tauri-wire-types`):
 * nothing here validates, formats, words or decides. This file is the thin
 * hand-written layer over them, what the Compose sheet needs that the wire does
 * not carry: the decoder, and which page is which.
 */

/**
 * Lenient on purpose, as the core is: a key a newer core adds must not break a
 * payment the sheet can still draw.
 */
internal val WireJson = Json { ignoreUnknownKeys = true }

/** `null` for a kind this sheet does not know or a body that is not a screen: it is left undrawn, never guessed at. */
internal fun parseScreen(json: String): Screen? =
  try {
    WireJson.decodeFromString(ScreenSerializer, json)
  } catch (_: SerializationException) {
    null
  } catch (_: IllegalArgumentException) {
    null
  }

internal fun encodeInput(input: Input): String = WireJson.encodeToString(InputSerializer, input)

/** Identifies the page: a redraw of the same page keeps it, a new page changes it. */
internal val Screen.key: String
  get() =
    when (this) {
      is Screen.Loading -> "loading"
      is Screen.ChooseMethod -> "choose"
      is Screen.Field -> "field:${method.code}:$index"
      is Screen.Country -> "country"
      is Screen.Review -> "review"
      is Screen.Confirming -> "confirming"
      is Screen.Waiting -> "waiting"
      is Screen.BankCheck -> "bankCheck"
      is Screen.Done -> "done"
    }

/** Where the page sits in the flow, so a transition knows forward from back. */
internal val Screen.order: Int
  get() =
    when (this) {
      is Screen.Loading -> 0
      is Screen.ChooseMethod -> 1
      is Screen.Field -> 1 + index.toInt()
      is Screen.Country -> 50
      is Screen.Review -> 100
      is Screen.Confirming -> 200
      is Screen.Waiting -> 201
      is Screen.BankCheck -> 202
      is Screen.Done -> 300
    }

/** The accent the view carries, whatever page it is on. */
internal fun Screen.accent(): String? =
  when (this) {
    is Screen.ChooseMethod -> chrome.accent
    is Screen.Field -> chrome.accent
    is Screen.Country -> chrome.accent
    is Screen.Review -> chrome.accent
    is Screen.Confirming -> chrome?.accent
    is Screen.Waiting -> chrome.accent
    is Screen.BankCheck -> chrome.accent
    is Screen.Done -> chrome?.accent
    is Screen.Loading -> null
  }
