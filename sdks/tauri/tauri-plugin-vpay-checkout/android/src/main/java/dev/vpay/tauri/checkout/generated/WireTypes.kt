// GENERATED FILE, DO NOT EDIT.
// Source: the Rust types of `vpay-checkout-core` (`core/src/wire.rs`, `flow.rs`, `wizard.rs`).
// Regenerate with: sdks/tauri/tauri-plugin-vpay-checkout/wire-types.sh generate

@file:kotlin.OptIn(kotlinx.serialization.ExperimentalSerializationApi::class)

package dev.vpay.tauri.checkout

/**
 * A button under a page: what it says and the input it sends.
 */
@kotlinx.serialization.Serializable
public data class ActionView(
    public val label: kotlin.String,
    /**
     * `done`, `tryAgain` or `otherMethod`: the input the host sends (`done`
     * closes the sheet).
     */
    public val action: kotlin.String
)

@kotlinx.serialization.Serializable
public enum class Brand {
    @kotlinx.serialization.SerialName("visa")
    Visa,
    @kotlinx.serialization.SerialName("mastercard")
    Mastercard,
    @kotlinx.serialization.SerialName("amex")
    Amex
}

@kotlinx.serialization.Serializable
public data class BrandView(
    public val code: Brand,
    public val label: kotlin.String,
    /**
     * The mark drawn at the end of the card field.
     */
    public val mark: kotlin.String
)

@kotlinx.serialization.Serializable
public data class CellView(
    public val text: kotlin.String,
    /**
     * The cell the next digit goes into.
     */
    public val active: kotlin.Boolean
)

/**
 * What every page of the form shares: the order strip and the frame's words.
 */
@kotlinx.serialization.Serializable
public data class Chrome(
    public val merchant: kotlin.String,
    public val initial: kotlin.String,
    /**
     * What is being bought: the strip's second line.
     */
    @kotlinx.serialization.EncodeDefault
    public val item: kotlin.String? = null,
    public val amountText: kotlin.String,
    /**
     * `#rrggbb` from the deployment's `primary_color`.
     */
    @kotlinx.serialization.EncodeDefault
    public val accent: kotlin.String? = null,
    /**
     * PNG or JPEG bytes of the deployment's logo, base64: drawn in the tile.
     */
    @kotlinx.serialization.EncodeDefault
    public val logoBase64: kotlin.String? = null,
    public val backLabel: kotlin.String,
    public val closeLabel: kotlin.String
)

@kotlinx.serialization.Serializable
public data class CountryRow(
    public val region: kotlin.String,
    public val name: kotlin.String,
    public val dial: kotlin.String,
    public val flag: FlagView,
    public val selected: kotlin.Boolean
)

@kotlinx.serialization.Serializable
public data class FieldView(
    public val name: kotlin.String,
    /**
     * `phone`, `text`, `email`, `card_number`, `expiry` or `cvc`: the keyboard.
     */
    public val kind: kotlin.String,
    /**
     * For a screen reader: the field is not labelled on screen.
     */
    public val label: kotlin.String,
    /**
     * The placeholder.
     */
    public val hint: kotlin.String,
    /**
     * What the field holds, formatted. A security code is never put back.
     */
    public val value: kotlin.String,
    /**
     * The most digits the host's input may hold, for the cells.
     */
    public val maxLen: kotlin.UInt,
    @kotlinx.serialization.EncodeDefault
    public val error: kotlin.String? = null,
    @kotlinx.serialization.EncodeDefault
    public val helper: Helper? = null,
    public val input: InputView
)

/**
 * A flag, as bands the view paints.
 */
@kotlinx.serialization.Serializable
public data class FlagView(
    public val layout: Layout,
    public val colors: kotlin.collections.List<kotlin.String>,
    public val weights: kotlin.collections.List<kotlin.UByte>,
    public val star: kotlin.Boolean
)

/**
 * The line under a field.
 */
@kotlinx.serialization.Serializable
public data class Helper(
    public val text: kotlin.String,
    /**
     * Drawn with a check icon.
     */
    public val ok: kotlin.Boolean
)

/**
 * What the payer did.
 */
@kotlinx.serialization.Serializable(with = InputSerializer::class)
public sealed interface Input {
    /**
     * A method card was tapped.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("selectMethod")
    public data class SelectMethod(
        public val code: kotlin.String
    ) : Input
    /**
     * The field page's text changed. The core formats it and answers with the
     * view to draw (the digits grouped, the brand, the helper line).
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("setField")
    public data class SetField(
        public val value: kotlin.String
    ) : Input
    /**
     * The "remember this number" switch was toggled.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("setRemember")
    public data class SetRemember(
        public val remember: kotlin.Boolean
    ) : Input
    /**
     * The country button, on the phone page.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("openCountries")
    public data object OpenCountries : Input
    /**
     * The country page's search text changed.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("searchCountries")
    public data class SearchCountries(
        public val query: kotlin.String
    ) : Input
    /**
     * A country was chosen on the country page.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("pickCountry")
    public data class PickCountry(
        public val region: kotlin.String
    ) : Input
    /**
     * A "Change" on the review page; `target` is the row's own.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("change")
    public data class Change(
        public val target: kotlin.String
    ) : Input
    /**
     * Continue, on a field page. The core validates the value first.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("next")
    public data object Next : Input
    /**
     * Back one page.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("back")
    public data object Back : Input
    /**
     * Pay, on the review page.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("pay")
    public data object Pay : Input
    /**
     * The payer wants out: Close, the scrim, a swipe down or the system back
     * gesture. Before Pay it leaves; while waiting it asks "Stop waiting?".
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("cancel")
    public data object Cancel : Input
    /**
     * Leave now, with no question. The host's own `dismiss`.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("close")
    public data object Close : Input
    /**
     * One second passed while waiting: redraw the time left. Local, no network.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("tick")
    public data object Tick : Input
    /**
     * "Keep waiting", on the "Stop waiting?" dialog.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("keepWaiting")
    public data object KeepWaiting : Input
    /**
     * "Stop waiting", on the "Stop waiting?" dialog.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("stopWaiting")
    public data object StopWaiting : Input
    /**
     * "Try again", on a payment that was not paid.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("tryAgain")
    public data object TryAgain : Input
    /**
     * "Use another method", on a payment that was not paid.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("otherMethod")
    public data object OtherMethod : Input
}

public object InputSerializer : kotlinx.serialization.KSerializer<Input> {
    override val descriptor: kotlinx.serialization.descriptors.SerialDescriptor =
        kotlinx.serialization.descriptors.buildClassSerialDescriptor("Input")

    override fun serialize(
        encoder: kotlinx.serialization.encoding.Encoder,
        value: Input,
    ) {
        val json = encoder as? kotlinx.serialization.json.JsonEncoder
            ?: throw kotlinx.serialization.SerializationException("Input can only be serialized as JSON")
        val format = json.json
        json.encodeJsonElement(
            when (value) {
                is Input.SelectMethod -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("selectMethod"))
                    val payload = format.encodeToJsonElement(Input.SelectMethod.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Input.SetField -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("setField"))
                    val payload = format.encodeToJsonElement(Input.SetField.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Input.SetRemember -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("setRemember"))
                    val payload = format.encodeToJsonElement(Input.SetRemember.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Input.OpenCountries -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("openCountries"))
                }
                is Input.SearchCountries -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("searchCountries"))
                    val payload = format.encodeToJsonElement(Input.SearchCountries.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Input.PickCountry -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("pickCountry"))
                    val payload = format.encodeToJsonElement(Input.PickCountry.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Input.Change -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("change"))
                    val payload = format.encodeToJsonElement(Input.Change.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Input.Next -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("next"))
                }
                is Input.Back -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("back"))
                }
                is Input.Pay -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("pay"))
                }
                is Input.Cancel -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("cancel"))
                }
                is Input.Close -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("close"))
                }
                is Input.Tick -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("tick"))
                }
                is Input.KeepWaiting -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("keepWaiting"))
                }
                is Input.StopWaiting -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("stopWaiting"))
                }
                is Input.TryAgain -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("tryAgain"))
                }
                is Input.OtherMethod -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("otherMethod"))
                }
            }
        )
    }

    override fun deserialize(decoder: kotlinx.serialization.encoding.Decoder): Input {
        val json = decoder as? kotlinx.serialization.json.JsonDecoder
            ?: throw kotlinx.serialization.SerializationException("Input can only be deserialized from JSON")
        val format = json.json
        val element = json.decodeJsonElement()
        if (element !is kotlinx.serialization.json.JsonObject) {
            throw kotlinx.serialization.SerializationException("Input must be encoded as a JSON object")
        }
        val tag = (element["kind"] as? kotlinx.serialization.json.JsonPrimitive)?.takeIf { it.isString }?.content
            ?: throw kotlinx.serialization.SerializationException("Input is missing its string tag field \"kind\"")
        val payload = kotlinx.serialization.json.JsonObject(element - "kind")
        return when (tag) {
            "selectMethod" -> format.decodeFromJsonElement(Input.SelectMethod.serializer(), payload)
            "setField" -> format.decodeFromJsonElement(Input.SetField.serializer(), payload)
            "setRemember" -> format.decodeFromJsonElement(Input.SetRemember.serializer(), payload)
            "openCountries" -> Input.OpenCountries
            "searchCountries" -> format.decodeFromJsonElement(Input.SearchCountries.serializer(), payload)
            "pickCountry" -> format.decodeFromJsonElement(Input.PickCountry.serializer(), payload)
            "change" -> format.decodeFromJsonElement(Input.Change.serializer(), payload)
            "next" -> Input.Next
            "back" -> Input.Back
            "pay" -> Input.Pay
            "cancel" -> Input.Cancel
            "close" -> Input.Close
            "tick" -> Input.Tick
            "keepWaiting" -> Input.KeepWaiting
            "stopWaiting" -> Input.StopWaiting
            "tryAgain" -> Input.TryAgain
            "otherMethod" -> Input.OtherMethod
            else -> throw kotlinx.serialization.SerializationException("Unknown Input tag: " + tag)
        }
    }
}

/**
 * How the input is drawn. The core decides what it holds.
 */
@kotlinx.serialization.Serializable(with = InputViewSerializer::class)
public sealed interface InputView {
    /**
     * One field with a country button at its start.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("phone")
    public data class Phone(
        public val region: kotlin.String,
        public val dial: kotlin.String,
        public val flag: FlagView,
        /**
         * More than one country is on offer: the button opens the country page.
         */
        public val canChoose: kotlin.Boolean,
        public val buttonLabel: kotlin.String
    ) : InputView
    /**
     * One field with a card icon at its start and the brand at its end.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("card")
    public data class Card(
        @kotlinx.serialization.EncodeDefault
        public val brand: BrandView? = null
    ) : InputView
    /**
     * One cell per group (the expiry) or per digit (the security code).
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("cells")
    public data class Cells(
        public val cells: kotlin.collections.List<CellView>,
        @kotlinx.serialization.EncodeDefault
        public val separator: kotlin.String? = null,
        public val masked: kotlin.Boolean
    ) : InputView
    /**
     * Any other field: one plain box.
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("text")
    public data object Text : InputView
}

public object InputViewSerializer : kotlinx.serialization.KSerializer<InputView> {
    override val descriptor: kotlinx.serialization.descriptors.SerialDescriptor =
        kotlinx.serialization.descriptors.buildClassSerialDescriptor("InputView")

    override fun serialize(
        encoder: kotlinx.serialization.encoding.Encoder,
        value: InputView,
    ) {
        val json = encoder as? kotlinx.serialization.json.JsonEncoder
            ?: throw kotlinx.serialization.SerializationException("InputView can only be serialized as JSON")
        val format = json.json
        json.encodeJsonElement(
            when (value) {
                is InputView.Phone -> kotlinx.serialization.json.buildJsonObject {
                    put("style", kotlinx.serialization.json.JsonPrimitive("phone"))
                    val payload = format.encodeToJsonElement(InputView.Phone.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is InputView.Card -> kotlinx.serialization.json.buildJsonObject {
                    put("style", kotlinx.serialization.json.JsonPrimitive("card"))
                    val payload = format.encodeToJsonElement(InputView.Card.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is InputView.Cells -> kotlinx.serialization.json.buildJsonObject {
                    put("style", kotlinx.serialization.json.JsonPrimitive("cells"))
                    val payload = format.encodeToJsonElement(InputView.Cells.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is InputView.Text -> kotlinx.serialization.json.buildJsonObject {
                    put("style", kotlinx.serialization.json.JsonPrimitive("text"))
                }
            }
        )
    }

    override fun deserialize(decoder: kotlinx.serialization.encoding.Decoder): InputView {
        val json = decoder as? kotlinx.serialization.json.JsonDecoder
            ?: throw kotlinx.serialization.SerializationException("InputView can only be deserialized from JSON")
        val format = json.json
        val element = json.decodeJsonElement()
        if (element !is kotlinx.serialization.json.JsonObject) {
            throw kotlinx.serialization.SerializationException("InputView must be encoded as a JSON object")
        }
        val tag = (element["style"] as? kotlinx.serialization.json.JsonPrimitive)?.takeIf { it.isString }?.content
            ?: throw kotlinx.serialization.SerializationException("InputView is missing its string tag field \"style\"")
        val payload = kotlinx.serialization.json.JsonObject(element - "style")
        return when (tag) {
            "phone" -> format.decodeFromJsonElement(InputView.Phone.serializer(), payload)
            "card" -> format.decodeFromJsonElement(InputView.Card.serializer(), payload)
            "cells" -> format.decodeFromJsonElement(InputView.Cells.serializer(), payload)
            "text" -> InputView.Text
            else -> throw kotlinx.serialization.SerializationException("Unknown InputView tag: " + tag)
        }
    }
}

/**
 * How a flag's colours are laid out. Drawn by the views, never an emoji, so a
 * phone without a flag font still shows the same flag.
 */
@kotlinx.serialization.Serializable
public enum class Layout {
    /**
     * Vertical bands, left to right.
     */
    @kotlinx.serialization.SerialName("columns")
    Columns,
    /**
     * Horizontal bands, top to bottom.
     */
    @kotlinx.serialization.SerialName("rows")
    Rows,
    /**
     * Bands across the diagonal, top-left to bottom-right.
     */
    @kotlinx.serialization.SerialName("diagonal")
    Diagonal
}

/**
 * One row of a segmented list: a tile, a small label over a value, a trailing.
 */
@kotlinx.serialization.Serializable
public data class ListRow(
    @kotlinx.serialization.EncodeDefault
    public val tile: TileView? = null,
    public val label: kotlin.String,
    public val value: kotlin.String,
    public val trailing: Trailing
)

@kotlinx.serialization.Serializable
public enum class MethodKind {
    @kotlinx.serialization.SerialName("mobile_money")
    MobileMoney,
    @kotlinx.serialization.SerialName("card")
    Card,
    @kotlinx.serialization.SerialName("other")
    Other
}

@kotlinx.serialization.Serializable
public data class MethodView(
    public val code: kotlin.String,
    public val label: kotlin.String,
    /**
     * The line under the name: "Pay from your MoMo number".
     */
    public val subtitle: kotlin.String,
    @kotlinx.serialization.EncodeDefault
    public val iconUrl: kotlin.String? = null,
    public val kind: MethodKind,
    public val tile: TileView
)

/**
 * What the host draws. The kind names the page: `loading`, `chooseMethod`,
 * `field` (one per field of the chosen method), `country`, `review`,
 * `confirming`, `waiting`, `bankCheck` and `done`.
 */
@kotlinx.serialization.Serializable(with = ScreenSerializer::class)
public sealed interface Screen {
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("loading")
    public data class Loading(
        public val text: kotlin.String
    ) : Screen
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("chooseMethod")
    public data class ChooseMethod(
        public val chrome: Chrome,
        public val title: kotlin.String,
        public val methods: kotlin.collections.List<MethodView>,
        public val unsupported: kotlin.collections.List<UnsupportedMethodView>,
        @kotlinx.serialization.EncodeDefault
        public val noneText: kotlin.String? = null
    ) : Screen
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("field")
    public data class Field(
        public val chrome: Chrome,
        /**
         * A previous page exists.
         */
        public val back: kotlin.Boolean,
        public val method: MethodView,
        /**
         * 1-based.
         */
        public val index: kotlin.UInt,
        public val total: kotlin.UInt,
        public val title: kotlin.String,
        /**
         * "Step 1 of 3. The digits on the front."
         */
        public val support: kotlin.String,
        public val field: FieldView,
        public val nextLabel: kotlin.String
    ) : Screen
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("country")
    public data class Country(
        public val chrome: Chrome,
        public val title: kotlin.String,
        public val support: kotlin.String,
        public val searchLabel: kotlin.String,
        public val query: kotlin.String,
        public val countries: kotlin.collections.List<CountryRow>,
        @kotlinx.serialization.EncodeDefault
        public val noneText: kotlin.String? = null
    ) : Screen
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("review")
    public data class Review(
        public val chrome: Chrome,
        public val back: kotlin.Boolean,
        public val title: kotlin.String,
        public val rows: kotlin.collections.List<ListRow>,
        @kotlinx.serialization.EncodeDefault
        public val problem: kotlin.String? = null,
        public val payLabel: kotlin.String
    ) : Screen
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("confirming")
    public data class Confirming(
        public val text: kotlin.String,
        @kotlinx.serialization.EncodeDefault
        public val chrome: Chrome? = null
    ) : Screen
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("waiting")
    public data class Waiting(
        public val chrome: Chrome,
        public val title: kotlin.String,
        public val support: kotlin.String,
        /**
         * "Time left", and the operator's fallback when vpay gave one.
         */
        public val rows: kotlin.collections.List<ListRow>,
        public val cancelLabel: kotlin.String,
        @kotlinx.serialization.EncodeDefault
        public val stop: StopDialog? = null,
        public val secondsLeft: kotlin.UInt
    ) : Screen
    /**
     * The bank's own page, for a card that asks the bank to confirm it. The page
     * itself is the host's to embed in the slot; the core does not emit this view
     * until vpay has a step that needs it (a redirect still ends `unavailable`).
     */
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("bankCheck")
    public data class BankCheck(
        public val chrome: Chrome,
        public val title: kotlin.String,
        public val support: kotlin.String,
        public val pageLabel: kotlin.String,
        public val cancelLabel: kotlin.String
    ) : Screen
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("done")
    public data class Done(
        /**
         * `succeeded`, `failed`, `canceled`, `timedOut`, `dismissed` or `unavailable`.
         */
        public val status: kotlin.String,
        /**
         * The order strip. Absent when the payment was never read.
         */
        @kotlinx.serialization.EncodeDefault
        public val chrome: Chrome? = null,
        public val title: kotlin.String,
        public val body: kotlin.String,
        /**
         * "Paid with", "Reference", "Tried with"...
         */
        public val rows: kotlin.collections.List<ListRow>,
        @kotlinx.serialization.EncodeDefault
        public val providerSaidLabel: kotlin.String? = null,
        @kotlinx.serialization.EncodeDefault
        public val providerReason: kotlin.String? = null,
        @kotlinx.serialization.EncodeDefault
        public val supportText: kotlin.String? = null,
        @kotlinx.serialization.EncodeDefault
        public val accent: kotlin.String? = null,
        public val primary: ActionView,
        @kotlinx.serialization.EncodeDefault
        public val secondary: ActionView? = null,
        /**
         * The payer left before any request went to their phone: nothing to tell
         * them, so the host closes at once instead of drawing a result page.
         */
        public val autoClose: kotlin.Boolean,
        /**
         * The core has said its last word: Close and Done close the sheet. Not so
         * on a payment that was not paid: the payer may try again.
         */
        public val isFinal: kotlin.Boolean
    ) : Screen
}

public object ScreenSerializer : kotlinx.serialization.KSerializer<Screen> {
    override val descriptor: kotlinx.serialization.descriptors.SerialDescriptor =
        kotlinx.serialization.descriptors.buildClassSerialDescriptor("Screen")

    override fun serialize(
        encoder: kotlinx.serialization.encoding.Encoder,
        value: Screen,
    ) {
        val json = encoder as? kotlinx.serialization.json.JsonEncoder
            ?: throw kotlinx.serialization.SerializationException("Screen can only be serialized as JSON")
        val format = json.json
        json.encodeJsonElement(
            when (value) {
                is Screen.Loading -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("loading"))
                    val payload = format.encodeToJsonElement(Screen.Loading.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Screen.ChooseMethod -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("chooseMethod"))
                    val payload = format.encodeToJsonElement(Screen.ChooseMethod.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Screen.Field -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("field"))
                    val payload = format.encodeToJsonElement(Screen.Field.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Screen.Country -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("country"))
                    val payload = format.encodeToJsonElement(Screen.Country.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Screen.Review -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("review"))
                    val payload = format.encodeToJsonElement(Screen.Review.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Screen.Confirming -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("confirming"))
                    val payload = format.encodeToJsonElement(Screen.Confirming.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Screen.Waiting -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("waiting"))
                    val payload = format.encodeToJsonElement(Screen.Waiting.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Screen.BankCheck -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("bankCheck"))
                    val payload = format.encodeToJsonElement(Screen.BankCheck.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Screen.Done -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("done"))
                    val payload = format.encodeToJsonElement(Screen.Done.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
            }
        )
    }

    override fun deserialize(decoder: kotlinx.serialization.encoding.Decoder): Screen {
        val json = decoder as? kotlinx.serialization.json.JsonDecoder
            ?: throw kotlinx.serialization.SerializationException("Screen can only be deserialized from JSON")
        val format = json.json
        val element = json.decodeJsonElement()
        if (element !is kotlinx.serialization.json.JsonObject) {
            throw kotlinx.serialization.SerializationException("Screen must be encoded as a JSON object")
        }
        val tag = (element["kind"] as? kotlinx.serialization.json.JsonPrimitive)?.takeIf { it.isString }?.content
            ?: throw kotlinx.serialization.SerializationException("Screen is missing its string tag field \"kind\"")
        val payload = kotlinx.serialization.json.JsonObject(element - "kind")
        return when (tag) {
            "loading" -> format.decodeFromJsonElement(Screen.Loading.serializer(), payload)
            "chooseMethod" -> format.decodeFromJsonElement(Screen.ChooseMethod.serializer(), payload)
            "field" -> format.decodeFromJsonElement(Screen.Field.serializer(), payload)
            "country" -> format.decodeFromJsonElement(Screen.Country.serializer(), payload)
            "review" -> format.decodeFromJsonElement(Screen.Review.serializer(), payload)
            "confirming" -> format.decodeFromJsonElement(Screen.Confirming.serializer(), payload)
            "waiting" -> format.decodeFromJsonElement(Screen.Waiting.serializer(), payload)
            "bankCheck" -> format.decodeFromJsonElement(Screen.BankCheck.serializer(), payload)
            "done" -> format.decodeFromJsonElement(Screen.Done.serializer(), payload)
            else -> throw kotlinx.serialization.SerializationException("Unknown Screen tag: " + tag)
        }
    }
}

/**
 * "Stop waiting?": a dialog over the waiting page.
 */
@kotlinx.serialization.Serializable
public data class StopDialog(
    public val title: kotlin.String,
    public val body: kotlin.String,
    public val stopLabel: kotlin.String,
    public val keepLabel: kotlin.String
)

/**
 * The 44dp tile at the start of a list row: a brand's colours and letters, a
 * glyph from the sheet's own set, an initial, or the rail's own icon (drawn
 * first when it is there).
 */
@kotlinx.serialization.Serializable
public data class TileView(
    /**
     * `card`, `phone`, `calendar`, `clock`, `help`, `receipt`, `bookmark`.
     */
    @kotlinx.serialization.EncodeDefault
    public val glyph: kotlin.String? = null,
    @kotlinx.serialization.EncodeDefault
    public val text: kotlin.String? = null,
    /**
     * `#rrggbb`. Absent: the host's own tonal tile.
     */
    @kotlinx.serialization.EncodeDefault
    public val background: kotlin.String? = null,
    @kotlinx.serialization.EncodeDefault
    public val foreground: kotlin.String? = null,
    @kotlinx.serialization.EncodeDefault
    public val iconUrl: kotlin.String? = null
)

/**
 * What ends a row: nothing, a chevron, a "Change" or a switch.
 */
@kotlinx.serialization.Serializable(with = TrailingSerializer::class)
public sealed interface Trailing {
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("none")
    public data object None : Trailing
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("change")
    public data class Change(
        public val label: kotlin.String,
        /**
         * Sent back as `Input::Change`.
         */
        public val target: kotlin.String
    ) : Trailing
    @kotlinx.serialization.Serializable
    @kotlinx.serialization.SerialName("switch")
    public data class Switch(
        public val checked: kotlin.Boolean,
        public val hint: kotlin.String
    ) : Trailing
}

public object TrailingSerializer : kotlinx.serialization.KSerializer<Trailing> {
    override val descriptor: kotlinx.serialization.descriptors.SerialDescriptor =
        kotlinx.serialization.descriptors.buildClassSerialDescriptor("Trailing")

    override fun serialize(
        encoder: kotlinx.serialization.encoding.Encoder,
        value: Trailing,
    ) {
        val json = encoder as? kotlinx.serialization.json.JsonEncoder
            ?: throw kotlinx.serialization.SerializationException("Trailing can only be serialized as JSON")
        val format = json.json
        json.encodeJsonElement(
            when (value) {
                is Trailing.None -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("none"))
                }
                is Trailing.Change -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("change"))
                    val payload = format.encodeToJsonElement(Trailing.Change.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
                is Trailing.Switch -> kotlinx.serialization.json.buildJsonObject {
                    put("kind", kotlinx.serialization.json.JsonPrimitive("switch"))
                    val payload = format.encodeToJsonElement(Trailing.Switch.serializer(), value) as kotlinx.serialization.json.JsonObject
                    payload.forEach { (key, element) -> put(key, element) }
                }
            }
        )
    }

    override fun deserialize(decoder: kotlinx.serialization.encoding.Decoder): Trailing {
        val json = decoder as? kotlinx.serialization.json.JsonDecoder
            ?: throw kotlinx.serialization.SerializationException("Trailing can only be deserialized from JSON")
        val format = json.json
        val element = json.decodeJsonElement()
        if (element !is kotlinx.serialization.json.JsonObject) {
            throw kotlinx.serialization.SerializationException("Trailing must be encoded as a JSON object")
        }
        val tag = (element["kind"] as? kotlinx.serialization.json.JsonPrimitive)?.takeIf { it.isString }?.content
            ?: throw kotlinx.serialization.SerializationException("Trailing is missing its string tag field \"kind\"")
        val payload = kotlinx.serialization.json.JsonObject(element - "kind")
        return when (tag) {
            "none" -> Trailing.None
            "change" -> format.decodeFromJsonElement(Trailing.Change.serializer(), payload)
            "switch" -> format.decodeFromJsonElement(Trailing.Switch.serializer(), payload)
            else -> throw kotlinx.serialization.SerializationException("Unknown Trailing tag: " + tag)
        }
    }
}

@kotlinx.serialization.Serializable
public enum class Unsupported {
    /**
     * Not allowed by `allowed_methods`.
     */
    @kotlinx.serialization.SerialName("notAllowed")
    NotAllowed,
    /**
     * A redirect rail (it needs a browser) or a flow this core does not know.
     */
    @kotlinx.serialization.SerialName("needsBrowser")
    NeedsBrowser,
    /**
     * Reserved: no field kind is unrenderable any more (an unknown kind is
     * drawn as text). Kept so the serialised vocabulary does not shrink.
     */
    @kotlinx.serialization.SerialName("unrenderableField")
    UnrenderableField
}

@kotlinx.serialization.Serializable
public data class UnsupportedMethodView(
    public val code: kotlin.String,
    public val label: kotlin.String,
    public val reason: Unsupported,
    public val text: kotlin.String
)
