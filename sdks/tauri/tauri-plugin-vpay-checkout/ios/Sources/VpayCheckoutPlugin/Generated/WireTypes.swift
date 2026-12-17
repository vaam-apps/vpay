// GENERATED FILE, DO NOT EDIT.
// Source: the Rust types of `vpay-checkout-core` (`core/src/wire.rs`, `flow.rs`, `wizard.rs`).
// Regenerate with: sdks/tauri/tauri-plugin-vpay-checkout/wire-types.sh generate
import Foundation

/// A button under a page: what it says and the input it sends.
public struct ActionView: Codable, Sendable {
    public let label: String
    /// `done`, `tryAgain` or `otherMethod`: the input the host sends (`done`
    /// closes the sheet).
    public let action: String

    private enum CodingKeys: String, CodingKey {
        case label = "label"
        case action = "action"
    }

    public init(label: String, action: String) {
        self.label = label
        self.action = action
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.label = try container.decode(String.self, forKey: .label)
        self.action = try container.decode(String.self, forKey: .action)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(label, forKey: .label)
        try container.encode(action, forKey: .action)
    }
}

public enum Brand: String, Codable, Sendable {
    case visa = "visa"
    case mastercard = "mastercard"
    case amex = "amex"
}

public struct BrandView: Codable, Sendable {
    public let code: Brand
    public let label: String
    /// The mark drawn at the end of the card field.
    public let mark: String

    private enum CodingKeys: String, CodingKey {
        case code = "code"
        case label = "label"
        case mark = "mark"
    }

    public init(code: Brand, label: String, mark: String) {
        self.code = code
        self.label = label
        self.mark = mark
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.code = try container.decode(Brand.self, forKey: .code)
        self.label = try container.decode(String.self, forKey: .label)
        self.mark = try container.decode(String.self, forKey: .mark)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(code, forKey: .code)
        try container.encode(label, forKey: .label)
        try container.encode(mark, forKey: .mark)
    }
}

public struct CellView: Codable, Sendable {
    public let text: String
    /// The cell the next digit goes into.
    public let active: Bool

    private enum CodingKeys: String, CodingKey {
        case text = "text"
        case active = "active"
    }

    public init(text: String, active: Bool) {
        self.text = text
        self.active = active
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.text = try container.decode(String.self, forKey: .text)
        self.active = try container.decode(Bool.self, forKey: .active)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(text, forKey: .text)
        try container.encode(active, forKey: .active)
    }
}

/// How the checkout window is presented. Defaults to `Sheet`, so a
/// caller that never heard of this option keeps the behaviour it always had.
///
/// Honoured on **Android and iOS only**. On desktop the payer's default
/// browser opens and on the web a popup does; both ignore this field.
public enum CheckoutPresentation: String, Codable, Sendable {
    /// A bottom sheet: a partial Custom Tab on Android (needs a browser that
    /// supports partial Custom Tabs; Chrome does, others may open full
    /// height) and a `.pageSheet` with a large detent on iOS.
    case sheet = "sheet"
    /// A normal full-screen browser window: a plain Custom Tab on Android
    /// and a `.fullScreen` `SFSafariViewController` on iOS.
    case fullScreen = "fullScreen"
}

/// One stop URL, already normalised by guest-JS the way the Flutter
/// controller's `StopUrlSpec` is: scheme, host, port and path only.
///
/// Query and fragment are ignored when matching (D2), so they are not carried
/// across this seam at all — there is nothing here for a host to compare
/// against them by mistake.
public struct CheckoutStopUrl: Codable, Sendable {
    /// URL scheme, lowercased by guest-JS (`"https"` in practice; a merchant
    /// may configure an app scheme, and the host must not assume otherwise).
    public let scheme: String
    /// Host, lowercased by guest-JS. Compared verbatim — no suffix matching,
    /// no wildcard.
    public let host: String
    /// Port, with the scheme's default already substituted by guest-JS (443
    /// for `https`, 80 for `http`), so a host never has to know what a
    /// default port is.
    public let port: UInt16
    /// Path, compared verbatim. Query and fragment are not part of the match.
    public let path: String

    private enum CodingKeys: String, CodingKey {
        case scheme = "scheme"
        case host = "host"
        case port = "port"
        case path = "path"
    }

    public init(scheme: String, host: String, port: UInt16, path: String) {
        self.scheme = scheme
        self.host = host
        self.port = port
        self.path = path
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.scheme = try container.decode(String.self, forKey: .scheme)
        self.host = try container.decode(String.self, forKey: .host)
        self.port = try container.decode(UInt16.self, forKey: .port)
        self.path = try container.decode(String.self, forKey: .path)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(scheme, forKey: .scheme)
        try container.encode(host, forKey: .host)
        try container.encode(port, forKey: .port)
        try container.encode(path, forKey: .path)
    }
}

/// The one event a host reports per `show` — exactly once, never twice, never
/// none.
public struct CheckoutWindowEvent: Codable, Sendable {
    /// Which signal occurred.
    public let outcome: CheckoutWindowOutcome
    /// The full deep-link URL, present only for
    /// `StopUrlReached`.
    ///
    /// **Diagnostics only.** Guest-JS reads nothing off it (D1); it exists so
    /// that a merchant debugging a stop-URL configuration can see what
    /// actually arrived.
    public let reachedUrl: String?

    private enum CodingKeys: String, CodingKey {
        case outcome = "outcome"
        case reachedUrl = "reachedUrl"
    }

    public init(outcome: CheckoutWindowOutcome, reachedUrl: String?) {
        self.outcome = outcome
        self.reachedUrl = reachedUrl
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.outcome = try container.decode(CheckoutWindowOutcome.self, forKey: .outcome)
        self.reachedUrl = try container.decodeIfPresent(String.self, forKey: .reachedUrl)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(outcome, forKey: .outcome)
        try container.encode(reachedUrl, forKey: .reachedUrl)
    }
}

/// Which of the two signals guest-JS's poll can be triggered by actually
/// happened.
///
/// Never a `succeeded`/`canceled`/`failed` member: the whole point of D1 is
/// that this seam **cannot** say that, and only the poll of
/// `/v1/browser/payment_intents/{id}` can.
public enum CheckoutWindowOutcome: String, Codable, Sendable {
    /// The payer closed the browser sheet — Done, back press, swipe-away —
    /// with no matching deep link having arrived.
    ///
    /// Since the browser cutover (D5, revised 2026-09-16) this is the
    /// **ordinary** end of a *successful* payment too, not only of a
    /// cancellation, which is exactly why D4 polls before answering.
    case dismissed = "dismissed"
    /// An **incoming deep link** (Android App Link, iOS Universal Link)
    /// matched one of `ShowCheckoutRequest::stop_urls` on
    /// scheme+host+port+path, query and fragment ignored (D2).
    ///
    /// **Unverified end to end on every platform**, for the same reason the
    /// Flutter plugin's is: a verified App Link / Universal Link needs an
    /// HTTPS origin serving `assetlinks.json` / `apple-app-site-association`
    /// for the merchant's own `success_url` host, and this repository serves
    /// neither. Every host therefore reports `Dismissed` in practice
    /// today; D1 and D4 make that correctness-complete.
    case stopUrlReached = "stopUrlReached"
}

/// What every page of the form shares: the order strip and the frame's words.
public struct Chrome: Codable, Sendable {
    public let merchant: String
    public let initial: String
    /// What is being bought: the strip's second line.
    public let item: String?
    public let amountText: String
    /// `#rrggbb` from the deployment's `primary_color`.
    public let accent: String?
    /// PNG or JPEG bytes of the deployment's logo, base64: drawn in the tile.
    public let logoBase64: String?
    public let backLabel: String
    public let closeLabel: String

    private enum CodingKeys: String, CodingKey {
        case merchant = "merchant"
        case initial = "initial"
        case item = "item"
        case amountText = "amountText"
        case accent = "accent"
        case logoBase64 = "logoBase64"
        case backLabel = "backLabel"
        case closeLabel = "closeLabel"
    }

    public init(merchant: String, initial: String, item: String?, amountText: String, accent: String?, logoBase64: String?, backLabel: String, closeLabel: String) {
        self.merchant = merchant
        self.initial = initial
        self.item = item
        self.amountText = amountText
        self.accent = accent
        self.logoBase64 = logoBase64
        self.backLabel = backLabel
        self.closeLabel = closeLabel
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.merchant = try container.decode(String.self, forKey: .merchant)
        self.initial = try container.decode(String.self, forKey: .initial)
        self.item = try container.decodeIfPresent(String.self, forKey: .item)
        self.amountText = try container.decode(String.self, forKey: .amountText)
        self.accent = try container.decodeIfPresent(String.self, forKey: .accent)
        self.logoBase64 = try container.decodeIfPresent(String.self, forKey: .logoBase64)
        self.backLabel = try container.decode(String.self, forKey: .backLabel)
        self.closeLabel = try container.decode(String.self, forKey: .closeLabel)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(merchant, forKey: .merchant)
        try container.encode(initial, forKey: .initial)
        try container.encode(item, forKey: .item)
        try container.encode(amountText, forKey: .amountText)
        try container.encode(accent, forKey: .accent)
        try container.encode(logoBase64, forKey: .logoBase64)
        try container.encode(backLabel, forKey: .backLabel)
        try container.encode(closeLabel, forKey: .closeLabel)
    }
}

public struct CountryRow: Codable, Sendable {
    public let region: String
    public let name: String
    public let dial: String
    public let flag: FlagView
    public let selected: Bool

    private enum CodingKeys: String, CodingKey {
        case region = "region"
        case name = "name"
        case dial = "dial"
        case flag = "flag"
        case selected = "selected"
    }

    public init(region: String, name: String, dial: String, flag: FlagView, selected: Bool) {
        self.region = region
        self.name = name
        self.dial = dial
        self.flag = flag
        self.selected = selected
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.region = try container.decode(String.self, forKey: .region)
        self.name = try container.decode(String.self, forKey: .name)
        self.dial = try container.decode(String.self, forKey: .dial)
        self.flag = try container.decode(FlagView.self, forKey: .flag)
        self.selected = try container.decode(Bool.self, forKey: .selected)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(region, forKey: .region)
        try container.encode(name, forKey: .name)
        try container.encode(dial, forKey: .dial)
        try container.encode(flag, forKey: .flag)
        try container.encode(selected, forKey: .selected)
    }
}

public struct FieldView: Codable, Sendable {
    public let name: String
    /// `phone`, `text`, `email`, `card_number`, `expiry` or `cvc`: the keyboard.
    public let kind: String
    /// For a screen reader: the field is not labelled on screen.
    public let label: String
    /// The placeholder.
    public let hint: String
    /// What the field holds, formatted. A security code is never put back.
    public let value: String
    /// The most digits the host's input may hold, for the cells.
    public let maxLen: UInt32
    public let error: String?
    public let helper: Helper?
    public let input: InputView

    private enum CodingKeys: String, CodingKey {
        case name = "name"
        case kind = "kind"
        case label = "label"
        case hint = "hint"
        case value = "value"
        case maxLen = "maxLen"
        case error = "error"
        case helper = "helper"
        case input = "input"
    }

    public init(name: String, kind: String, label: String, hint: String, value: String, maxLen: UInt32, error: String?, helper: Helper?, input: InputView) {
        self.name = name
        self.kind = kind
        self.label = label
        self.hint = hint
        self.value = value
        self.maxLen = maxLen
        self.error = error
        self.helper = helper
        self.input = input
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.name = try container.decode(String.self, forKey: .name)
        self.kind = try container.decode(String.self, forKey: .kind)
        self.label = try container.decode(String.self, forKey: .label)
        self.hint = try container.decode(String.self, forKey: .hint)
        self.value = try container.decode(String.self, forKey: .value)
        self.maxLen = try container.decode(UInt32.self, forKey: .maxLen)
        self.error = try container.decodeIfPresent(String.self, forKey: .error)
        self.helper = try container.decodeIfPresent(Helper.self, forKey: .helper)
        self.input = try container.decode(InputView.self, forKey: .input)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(name, forKey: .name)
        try container.encode(kind, forKey: .kind)
        try container.encode(label, forKey: .label)
        try container.encode(hint, forKey: .hint)
        try container.encode(value, forKey: .value)
        try container.encode(maxLen, forKey: .maxLen)
        try container.encode(error, forKey: .error)
        try container.encode(helper, forKey: .helper)
        try container.encode(input, forKey: .input)
    }
}

/// A flag, as bands the view paints.
public struct FlagView: Codable, Sendable {
    public let layout: Layout
    public let colors: [String]
    public let weights: [UInt8]
    public let star: Bool

    private enum CodingKeys: String, CodingKey {
        case layout = "layout"
        case colors = "colors"
        case weights = "weights"
        case star = "star"
    }

    public init(layout: Layout, colors: [String], weights: [UInt8], star: Bool) {
        self.layout = layout
        self.colors = colors
        self.weights = weights
        self.star = star
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.layout = try container.decode(Layout.self, forKey: .layout)
        self.colors = try container.decode([String].self, forKey: .colors)
        self.weights = try container.decode([UInt8].self, forKey: .weights)
        self.star = try container.decode(Bool.self, forKey: .star)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(layout, forKey: .layout)
        try container.encode(colors, forKey: .colors)
        try container.encode(weights, forKey: .weights)
        try container.encode(star, forKey: .star)
    }
}

/// The line under a field.
public struct Helper: Codable, Sendable {
    public let text: String
    /// Drawn with a check icon.
    public let ok: Bool

    private enum CodingKeys: String, CodingKey {
        case text = "text"
        case ok = "ok"
    }

    public init(text: String, ok: Bool) {
        self.text = text
        self.ok = ok
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.text = try container.decode(String.self, forKey: .text)
        self.ok = try container.decode(Bool.self, forKey: .ok)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(text, forKey: .text)
        try container.encode(ok, forKey: .ok)
    }
}

/// What the payer did.
public enum Input: Sendable {
    /// A method card was tapped.
    case selectMethod(InputSelectMethodData)
    /// The field page's text changed. The core formats it and answers with the
    /// view to draw (the digits grouped, the brand, the helper line).
    case setField(InputSetFieldData)
    /// The "remember this number" switch was toggled.
    case setRemember(InputSetRememberData)
    /// The country button, on the phone page.
    case openCountries
    /// The country page's search text changed.
    case searchCountries(InputSearchCountriesData)
    /// A country was chosen on the country page.
    case pickCountry(InputPickCountryData)
    /// A "Change" on the review page; `target` is the row's own.
    case change(InputChangeData)
    /// Continue, on a field page. The core validates the value first.
    case next
    /// Back one page.
    case back
    /// Pay, on the review page.
    case pay
    /// The payer wants out: Close, the scrim, a swipe down or the system back
    /// gesture. Before Pay it leaves; while waiting it asks "Stop waiting?".
    case cancel
    /// Leave now, with no question. The host's own `dismiss`.
    case close
    /// One second passed while waiting: redraw the time left. Local, no network.
    case tick
    /// "Keep waiting", on the "Stop waiting?" dialog.
    case keepWaiting
    /// "Stop waiting", on the "Stop waiting?" dialog.
    case stopWaiting
    /// "Try again", on a payment that was not paid.
    case tryAgain
    /// "Use another method", on a payment that was not paid.
    case otherMethod
}
/// A method card was tapped.
public struct InputSelectMethodData: Codable, Sendable {
    public let code: String
}

/// The field page's text changed. The core formats it and answers with the
/// view to draw (the digits grouped, the brand, the helper line).
public struct InputSetFieldData: Codable, Sendable {
    public let value: String
}

/// The "remember this number" switch was toggled.
public struct InputSetRememberData: Codable, Sendable {
    public let remember: Bool
}

/// The country page's search text changed.
public struct InputSearchCountriesData: Codable, Sendable {
    public let query: String
}

/// A country was chosen on the country page.
public struct InputPickCountryData: Codable, Sendable {
    public let region: String
}

/// A "Change" on the review page; `target` is the row's own.
public struct InputChangeData: Codable, Sendable {
    public let target: String
}

// MARK: - Input Codable Implementation
extension Input: Codable {
    private struct CodingKeys: CodingKey {
        let stringValue: String
        var intValue: Int? { nil }
        init(_ stringValue: String) { self.stringValue = stringValue }
        init?(stringValue: String) { self.stringValue = stringValue }
        init?(intValue: Int) { nil }
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let tag = try container.decode(String.self, forKey: CodingKeys("kind"))
        switch tag {
        case "selectMethod":
            let codeValue = try container.decode(String.self, forKey: CodingKeys("code"))
            self = .selectMethod(InputSelectMethodData(code: codeValue))
        case "setField":
            let valueValue = try container.decode(String.self, forKey: CodingKeys("value"))
            self = .setField(InputSetFieldData(value: valueValue))
        case "setRemember":
            let rememberValue = try container.decode(Bool.self, forKey: CodingKeys("remember"))
            self = .setRemember(InputSetRememberData(remember: rememberValue))
        case "openCountries":
            self = .openCountries
        case "searchCountries":
            let queryValue = try container.decode(String.self, forKey: CodingKeys("query"))
            self = .searchCountries(InputSearchCountriesData(query: queryValue))
        case "pickCountry":
            let regionValue = try container.decode(String.self, forKey: CodingKeys("region"))
            self = .pickCountry(InputPickCountryData(region: regionValue))
        case "change":
            let targetValue = try container.decode(String.self, forKey: CodingKeys("target"))
            self = .change(InputChangeData(target: targetValue))
        case "next":
            self = .next
        case "back":
            self = .back
        case "pay":
            self = .pay
        case "cancel":
            self = .cancel
        case "close":
            self = .close
        case "tick":
            self = .tick
        case "keepWaiting":
            self = .keepWaiting
        case "stopWaiting":
            self = .stopWaiting
        case "tryAgain":
            self = .tryAgain
        case "otherMethod":
            self = .otherMethod
        default:
            throw DecodingError.dataCorrupted(DecodingError.Context(codingPath: decoder.codingPath, debugDescription: "Unknown variant \(tag)"))
        }
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .selectMethod(let data):
            try container.encode("selectMethod", forKey: CodingKeys("kind"))
            try container.encode(data.code, forKey: CodingKeys("code"))
        case .setField(let data):
            try container.encode("setField", forKey: CodingKeys("kind"))
            try container.encode(data.value, forKey: CodingKeys("value"))
        case .setRemember(let data):
            try container.encode("setRemember", forKey: CodingKeys("kind"))
            try container.encode(data.remember, forKey: CodingKeys("remember"))
        case .openCountries:
            try container.encode("openCountries", forKey: CodingKeys("kind"))
        case .searchCountries(let data):
            try container.encode("searchCountries", forKey: CodingKeys("kind"))
            try container.encode(data.query, forKey: CodingKeys("query"))
        case .pickCountry(let data):
            try container.encode("pickCountry", forKey: CodingKeys("kind"))
            try container.encode(data.region, forKey: CodingKeys("region"))
        case .change(let data):
            try container.encode("change", forKey: CodingKeys("kind"))
            try container.encode(data.target, forKey: CodingKeys("target"))
        case .next:
            try container.encode("next", forKey: CodingKeys("kind"))
        case .back:
            try container.encode("back", forKey: CodingKeys("kind"))
        case .pay:
            try container.encode("pay", forKey: CodingKeys("kind"))
        case .cancel:
            try container.encode("cancel", forKey: CodingKeys("kind"))
        case .close:
            try container.encode("close", forKey: CodingKeys("kind"))
        case .tick:
            try container.encode("tick", forKey: CodingKeys("kind"))
        case .keepWaiting:
            try container.encode("keepWaiting", forKey: CodingKeys("kind"))
        case .stopWaiting:
            try container.encode("stopWaiting", forKey: CodingKeys("kind"))
        case .tryAgain:
            try container.encode("tryAgain", forKey: CodingKeys("kind"))
        case .otherMethod:
            try container.encode("otherMethod", forKey: CodingKeys("kind"))
        }
    }
}


/// How the input is drawn. The core decides what it holds.
public enum InputView: Sendable {
    /// One field with a country button at its start.
    case phone(InputViewPhoneData)
    /// One field with a card icon at its start and the brand at its end.
    case card(InputViewCardData)
    /// One cell per group (the expiry) or per digit (the security code).
    case cells(InputViewCellsData)
    /// Any other field: one plain box.
    case text
}
/// One field with a country button at its start.
public struct InputViewPhoneData: Codable, Sendable {
    public let region: String
    public let dial: String
    public let flag: FlagView
    /// More than one country is on offer: the button opens the country page.
    public let canChoose: Bool
    public let buttonLabel: String
}

/// One field with a card icon at its start and the brand at its end.
public struct InputViewCardData: Codable, Sendable {
    public let brand: BrandView?
}

/// One cell per group (the expiry) or per digit (the security code).
public struct InputViewCellsData: Codable, Sendable {
    public let cells: [CellView]
    public let separator: String?
    public let masked: Bool
}

// MARK: - InputView Codable Implementation
extension InputView: Codable {
    private struct CodingKeys: CodingKey {
        let stringValue: String
        var intValue: Int? { nil }
        init(_ stringValue: String) { self.stringValue = stringValue }
        init?(stringValue: String) { self.stringValue = stringValue }
        init?(intValue: Int) { nil }
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let tag = try container.decode(String.self, forKey: CodingKeys("style"))
        switch tag {
        case "phone":
            let regionValue = try container.decode(String.self, forKey: CodingKeys("region"))
            let dialValue = try container.decode(String.self, forKey: CodingKeys("dial"))
            let flagValue = try container.decode(FlagView.self, forKey: CodingKeys("flag"))
            let canChooseValue = try container.decode(Bool.self, forKey: CodingKeys("canChoose"))
            let buttonLabelValue = try container.decode(String.self, forKey: CodingKeys("buttonLabel"))
            self = .phone(InputViewPhoneData(region: regionValue, dial: dialValue, flag: flagValue, canChoose: canChooseValue, buttonLabel: buttonLabelValue))
        case "card":
            let brandValue = try container.decodeIfPresent(BrandView.self, forKey: CodingKeys("brand"))
            self = .card(InputViewCardData(brand: brandValue))
        case "cells":
            let cellsValue = try container.decode([CellView].self, forKey: CodingKeys("cells"))
            let separatorValue = try container.decodeIfPresent(String.self, forKey: CodingKeys("separator"))
            let maskedValue = try container.decode(Bool.self, forKey: CodingKeys("masked"))
            self = .cells(InputViewCellsData(cells: cellsValue, separator: separatorValue, masked: maskedValue))
        case "text":
            self = .text
        default:
            throw DecodingError.dataCorrupted(DecodingError.Context(codingPath: decoder.codingPath, debugDescription: "Unknown variant \(tag)"))
        }
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .phone(let data):
            try container.encode("phone", forKey: CodingKeys("style"))
            try container.encode(data.region, forKey: CodingKeys("region"))
            try container.encode(data.dial, forKey: CodingKeys("dial"))
            try container.encode(data.flag, forKey: CodingKeys("flag"))
            try container.encode(data.canChoose, forKey: CodingKeys("canChoose"))
            try container.encode(data.buttonLabel, forKey: CodingKeys("buttonLabel"))
        case .card(let data):
            try container.encode("card", forKey: CodingKeys("style"))
            try container.encode(data.brand, forKey: CodingKeys("brand"))
        case .cells(let data):
            try container.encode("cells", forKey: CodingKeys("style"))
            try container.encode(data.cells, forKey: CodingKeys("cells"))
            try container.encode(data.separator, forKey: CodingKeys("separator"))
            try container.encode(data.masked, forKey: CodingKeys("masked"))
        case .text:
            try container.encode("text", forKey: CodingKeys("style"))
        }
    }
}


/// How a flag's colours are laid out. Drawn by the views, never an emoji, so a
/// phone without a flag font still shows the same flag.
public enum Layout: String, Codable, Sendable {
    /// Vertical bands, left to right.
    case columns = "columns"
    /// Horizontal bands, top to bottom.
    case rows = "rows"
    /// Bands across the diagonal, top-left to bottom-right.
    case diagonal = "diagonal"
}

/// One row of a segmented list: a tile, a small label over a value, a trailing.
public struct ListRow: Codable, Sendable {
    public let tile: TileView?
    public let label: String
    public let value: String
    public let trailing: Trailing

    private enum CodingKeys: String, CodingKey {
        case tile = "tile"
        case label = "label"
        case value = "value"
        case trailing = "trailing"
    }

    public init(tile: TileView?, label: String, value: String, trailing: Trailing) {
        self.tile = tile
        self.label = label
        self.value = value
        self.trailing = trailing
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.tile = try container.decodeIfPresent(TileView.self, forKey: .tile)
        self.label = try container.decode(String.self, forKey: .label)
        self.value = try container.decode(String.self, forKey: .value)
        self.trailing = try container.decode(Trailing.self, forKey: .trailing)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(tile, forKey: .tile)
        try container.encode(label, forKey: .label)
        try container.encode(value, forKey: .value)
        try container.encode(trailing, forKey: .trailing)
    }
}

public enum MethodKind: String, Codable, Sendable {
    case mobileMoney = "mobile_money"
    case card = "card"
    case other = "other"
}

public struct MethodView: Codable, Sendable {
    public let code: String
    public let label: String
    /// The line under the name: "Pay from your MoMo number".
    public let subtitle: String
    public let iconUrl: String?
    public let kind: MethodKind
    public let tile: TileView

    private enum CodingKeys: String, CodingKey {
        case code = "code"
        case label = "label"
        case subtitle = "subtitle"
        case iconUrl = "iconUrl"
        case kind = "kind"
        case tile = "tile"
    }

    public init(code: String, label: String, subtitle: String, iconUrl: String?, kind: MethodKind, tile: TileView) {
        self.code = code
        self.label = label
        self.subtitle = subtitle
        self.iconUrl = iconUrl
        self.kind = kind
        self.tile = tile
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.code = try container.decode(String.self, forKey: .code)
        self.label = try container.decode(String.self, forKey: .label)
        self.subtitle = try container.decode(String.self, forKey: .subtitle)
        self.iconUrl = try container.decodeIfPresent(String.self, forKey: .iconUrl)
        self.kind = try container.decode(MethodKind.self, forKey: .kind)
        self.tile = try container.decode(TileView.self, forKey: .tile)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(code, forKey: .code)
        try container.encode(label, forKey: .label)
        try container.encode(subtitle, forKey: .subtitle)
        try container.encode(iconUrl, forKey: .iconUrl)
        try container.encode(kind, forKey: .kind)
        try container.encode(tile, forKey: .tile)
    }
}

/// What the host draws. The kind names the page: `loading`, `chooseMethod`,
/// `field` (one per field of the chosen method), `country`, `review`,
/// `confirming`, `waiting`, `bankCheck` and `done`.
public enum Screen: Sendable {
    case loading(ScreenLoadingData)
    case chooseMethod(ScreenChooseMethodData)
    case field(ScreenFieldData)
    case country(ScreenCountryData)
    case review(ScreenReviewData)
    case confirming(ScreenConfirmingData)
    case waiting(ScreenWaitingData)
    /// The bank's own page, for a card that asks the bank to confirm it. The page
    /// itself is the host's to embed in the slot; the core does not emit this view
    /// until vpay has a step that needs it (a redirect still ends `unavailable`).
    case bankCheck(ScreenBankCheckData)
    case done(ScreenDoneData)
}
public struct ScreenLoadingData: Codable, Sendable {
    public let text: String
}

public struct ScreenChooseMethodData: Codable, Sendable {
    public let chrome: Chrome
    public let title: String
    public let methods: [MethodView]
    public let unsupported: [UnsupportedMethodView]
    public let noneText: String?
}

public struct ScreenFieldData: Codable, Sendable {
    public let chrome: Chrome
    /// A previous page exists.
    public let back: Bool
    public let method: MethodView
    /// 1-based.
    public let index: UInt32
    public let total: UInt32
    public let title: String
    /// "Step 1 of 3. The digits on the front."
    public let support: String
    public let field: FieldView
    public let nextLabel: String
}

public struct ScreenCountryData: Codable, Sendable {
    public let chrome: Chrome
    public let title: String
    public let support: String
    public let searchLabel: String
    public let query: String
    public let countries: [CountryRow]
    public let noneText: String?
}

public struct ScreenReviewData: Codable, Sendable {
    public let chrome: Chrome
    public let back: Bool
    public let title: String
    public let rows: [ListRow]
    public let problem: String?
    public let payLabel: String
}

public struct ScreenConfirmingData: Codable, Sendable {
    public let text: String
    public let chrome: Chrome?
}

public struct ScreenWaitingData: Codable, Sendable {
    public let chrome: Chrome
    public let title: String
    public let support: String
    /// "Time left", and the operator's fallback when vpay gave one.
    public let rows: [ListRow]
    public let cancelLabel: String
    public let stop: StopDialog?
    public let secondsLeft: UInt32
}

/// The bank's own page, for a card that asks the bank to confirm it. The page
/// itself is the host's to embed in the slot; the core does not emit this view
/// until vpay has a step that needs it (a redirect still ends `unavailable`).
public struct ScreenBankCheckData: Codable, Sendable {
    public let chrome: Chrome
    public let title: String
    public let support: String
    public let pageLabel: String
    public let cancelLabel: String
}

public struct ScreenDoneData: Codable, Sendable {
    /// `succeeded`, `failed`, `canceled`, `timedOut`, `dismissed` or `unavailable`.
    public let status: String
    /// The order strip. Absent when the payment was never read.
    public let chrome: Chrome?
    public let title: String
    public let body: String
    /// "Paid with", "Reference", "Tried with"...
    public let rows: [ListRow]
    public let providerSaidLabel: String?
    public let providerReason: String?
    public let supportText: String?
    public let accent: String?
    public let primary: ActionView
    public let secondary: ActionView?
    /// The payer left before any request went to their phone: nothing to tell
    /// them, so the host closes at once instead of drawing a result page.
    public let autoClose: Bool
    /// The core has said its last word: Close and Done close the sheet. Not so
    /// on a payment that was not paid: the payer may try again.
    public let isFinal: Bool
}

// MARK: - Screen Codable Implementation
extension Screen: Codable {
    private struct CodingKeys: CodingKey {
        let stringValue: String
        var intValue: Int? { nil }
        init(_ stringValue: String) { self.stringValue = stringValue }
        init?(stringValue: String) { self.stringValue = stringValue }
        init?(intValue: Int) { nil }
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let tag = try container.decode(String.self, forKey: CodingKeys("kind"))
        switch tag {
        case "loading":
            let textValue = try container.decode(String.self, forKey: CodingKeys("text"))
            self = .loading(ScreenLoadingData(text: textValue))
        case "chooseMethod":
            let chromeValue = try container.decode(Chrome.self, forKey: CodingKeys("chrome"))
            let titleValue = try container.decode(String.self, forKey: CodingKeys("title"))
            let methodsValue = try container.decode([MethodView].self, forKey: CodingKeys("methods"))
            let unsupportedValue = try container.decode([UnsupportedMethodView].self, forKey: CodingKeys("unsupported"))
            let noneTextValue = try container.decodeIfPresent(String.self, forKey: CodingKeys("noneText"))
            self = .chooseMethod(ScreenChooseMethodData(chrome: chromeValue, title: titleValue, methods: methodsValue, unsupported: unsupportedValue, noneText: noneTextValue))
        case "field":
            let chromeValue = try container.decode(Chrome.self, forKey: CodingKeys("chrome"))
            let backValue = try container.decode(Bool.self, forKey: CodingKeys("back"))
            let methodValue = try container.decode(MethodView.self, forKey: CodingKeys("method"))
            let indexValue = try container.decode(UInt32.self, forKey: CodingKeys("index"))
            let totalValue = try container.decode(UInt32.self, forKey: CodingKeys("total"))
            let titleValue = try container.decode(String.self, forKey: CodingKeys("title"))
            let supportValue = try container.decode(String.self, forKey: CodingKeys("support"))
            let fieldValue = try container.decode(FieldView.self, forKey: CodingKeys("field"))
            let nextLabelValue = try container.decode(String.self, forKey: CodingKeys("nextLabel"))
            self = .field(ScreenFieldData(chrome: chromeValue, back: backValue, method: methodValue, index: indexValue, total: totalValue, title: titleValue, support: supportValue, field: fieldValue, nextLabel: nextLabelValue))
        case "country":
            let chromeValue = try container.decode(Chrome.self, forKey: CodingKeys("chrome"))
            let titleValue = try container.decode(String.self, forKey: CodingKeys("title"))
            let supportValue = try container.decode(String.self, forKey: CodingKeys("support"))
            let searchLabelValue = try container.decode(String.self, forKey: CodingKeys("searchLabel"))
            let queryValue = try container.decode(String.self, forKey: CodingKeys("query"))
            let countriesValue = try container.decode([CountryRow].self, forKey: CodingKeys("countries"))
            let noneTextValue = try container.decodeIfPresent(String.self, forKey: CodingKeys("noneText"))
            self = .country(ScreenCountryData(chrome: chromeValue, title: titleValue, support: supportValue, searchLabel: searchLabelValue, query: queryValue, countries: countriesValue, noneText: noneTextValue))
        case "review":
            let chromeValue = try container.decode(Chrome.self, forKey: CodingKeys("chrome"))
            let backValue = try container.decode(Bool.self, forKey: CodingKeys("back"))
            let titleValue = try container.decode(String.self, forKey: CodingKeys("title"))
            let rowsValue = try container.decode([ListRow].self, forKey: CodingKeys("rows"))
            let problemValue = try container.decodeIfPresent(String.self, forKey: CodingKeys("problem"))
            let payLabelValue = try container.decode(String.self, forKey: CodingKeys("payLabel"))
            self = .review(ScreenReviewData(chrome: chromeValue, back: backValue, title: titleValue, rows: rowsValue, problem: problemValue, payLabel: payLabelValue))
        case "confirming":
            let textValue = try container.decode(String.self, forKey: CodingKeys("text"))
            let chromeValue = try container.decodeIfPresent(Chrome.self, forKey: CodingKeys("chrome"))
            self = .confirming(ScreenConfirmingData(text: textValue, chrome: chromeValue))
        case "waiting":
            let chromeValue = try container.decode(Chrome.self, forKey: CodingKeys("chrome"))
            let titleValue = try container.decode(String.self, forKey: CodingKeys("title"))
            let supportValue = try container.decode(String.self, forKey: CodingKeys("support"))
            let rowsValue = try container.decode([ListRow].self, forKey: CodingKeys("rows"))
            let cancelLabelValue = try container.decode(String.self, forKey: CodingKeys("cancelLabel"))
            let stopValue = try container.decodeIfPresent(StopDialog.self, forKey: CodingKeys("stop"))
            let secondsLeftValue = try container.decode(UInt32.self, forKey: CodingKeys("secondsLeft"))
            self = .waiting(ScreenWaitingData(chrome: chromeValue, title: titleValue, support: supportValue, rows: rowsValue, cancelLabel: cancelLabelValue, stop: stopValue, secondsLeft: secondsLeftValue))
        case "bankCheck":
            let chromeValue = try container.decode(Chrome.self, forKey: CodingKeys("chrome"))
            let titleValue = try container.decode(String.self, forKey: CodingKeys("title"))
            let supportValue = try container.decode(String.self, forKey: CodingKeys("support"))
            let pageLabelValue = try container.decode(String.self, forKey: CodingKeys("pageLabel"))
            let cancelLabelValue = try container.decode(String.self, forKey: CodingKeys("cancelLabel"))
            self = .bankCheck(ScreenBankCheckData(chrome: chromeValue, title: titleValue, support: supportValue, pageLabel: pageLabelValue, cancelLabel: cancelLabelValue))
        case "done":
            let statusValue = try container.decode(String.self, forKey: CodingKeys("status"))
            let chromeValue = try container.decodeIfPresent(Chrome.self, forKey: CodingKeys("chrome"))
            let titleValue = try container.decode(String.self, forKey: CodingKeys("title"))
            let bodyValue = try container.decode(String.self, forKey: CodingKeys("body"))
            let rowsValue = try container.decode([ListRow].self, forKey: CodingKeys("rows"))
            let providerSaidLabelValue = try container.decodeIfPresent(String.self, forKey: CodingKeys("providerSaidLabel"))
            let providerReasonValue = try container.decodeIfPresent(String.self, forKey: CodingKeys("providerReason"))
            let supportTextValue = try container.decodeIfPresent(String.self, forKey: CodingKeys("supportText"))
            let accentValue = try container.decodeIfPresent(String.self, forKey: CodingKeys("accent"))
            let primaryValue = try container.decode(ActionView.self, forKey: CodingKeys("primary"))
            let secondaryValue = try container.decodeIfPresent(ActionView.self, forKey: CodingKeys("secondary"))
            let autoCloseValue = try container.decode(Bool.self, forKey: CodingKeys("autoClose"))
            let isFinalValue = try container.decode(Bool.self, forKey: CodingKeys("isFinal"))
            self = .done(ScreenDoneData(status: statusValue, chrome: chromeValue, title: titleValue, body: bodyValue, rows: rowsValue, providerSaidLabel: providerSaidLabelValue, providerReason: providerReasonValue, supportText: supportTextValue, accent: accentValue, primary: primaryValue, secondary: secondaryValue, autoClose: autoCloseValue, isFinal: isFinalValue))
        default:
            throw DecodingError.dataCorrupted(DecodingError.Context(codingPath: decoder.codingPath, debugDescription: "Unknown variant \(tag)"))
        }
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .loading(let data):
            try container.encode("loading", forKey: CodingKeys("kind"))
            try container.encode(data.text, forKey: CodingKeys("text"))
        case .chooseMethod(let data):
            try container.encode("chooseMethod", forKey: CodingKeys("kind"))
            try container.encode(data.chrome, forKey: CodingKeys("chrome"))
            try container.encode(data.title, forKey: CodingKeys("title"))
            try container.encode(data.methods, forKey: CodingKeys("methods"))
            try container.encode(data.unsupported, forKey: CodingKeys("unsupported"))
            try container.encode(data.noneText, forKey: CodingKeys("noneText"))
        case .field(let data):
            try container.encode("field", forKey: CodingKeys("kind"))
            try container.encode(data.chrome, forKey: CodingKeys("chrome"))
            try container.encode(data.back, forKey: CodingKeys("back"))
            try container.encode(data.method, forKey: CodingKeys("method"))
            try container.encode(data.index, forKey: CodingKeys("index"))
            try container.encode(data.total, forKey: CodingKeys("total"))
            try container.encode(data.title, forKey: CodingKeys("title"))
            try container.encode(data.support, forKey: CodingKeys("support"))
            try container.encode(data.field, forKey: CodingKeys("field"))
            try container.encode(data.nextLabel, forKey: CodingKeys("nextLabel"))
        case .country(let data):
            try container.encode("country", forKey: CodingKeys("kind"))
            try container.encode(data.chrome, forKey: CodingKeys("chrome"))
            try container.encode(data.title, forKey: CodingKeys("title"))
            try container.encode(data.support, forKey: CodingKeys("support"))
            try container.encode(data.searchLabel, forKey: CodingKeys("searchLabel"))
            try container.encode(data.query, forKey: CodingKeys("query"))
            try container.encode(data.countries, forKey: CodingKeys("countries"))
            try container.encode(data.noneText, forKey: CodingKeys("noneText"))
        case .review(let data):
            try container.encode("review", forKey: CodingKeys("kind"))
            try container.encode(data.chrome, forKey: CodingKeys("chrome"))
            try container.encode(data.back, forKey: CodingKeys("back"))
            try container.encode(data.title, forKey: CodingKeys("title"))
            try container.encode(data.rows, forKey: CodingKeys("rows"))
            try container.encode(data.problem, forKey: CodingKeys("problem"))
            try container.encode(data.payLabel, forKey: CodingKeys("payLabel"))
        case .confirming(let data):
            try container.encode("confirming", forKey: CodingKeys("kind"))
            try container.encode(data.text, forKey: CodingKeys("text"))
            try container.encode(data.chrome, forKey: CodingKeys("chrome"))
        case .waiting(let data):
            try container.encode("waiting", forKey: CodingKeys("kind"))
            try container.encode(data.chrome, forKey: CodingKeys("chrome"))
            try container.encode(data.title, forKey: CodingKeys("title"))
            try container.encode(data.support, forKey: CodingKeys("support"))
            try container.encode(data.rows, forKey: CodingKeys("rows"))
            try container.encode(data.cancelLabel, forKey: CodingKeys("cancelLabel"))
            try container.encode(data.stop, forKey: CodingKeys("stop"))
            try container.encode(data.secondsLeft, forKey: CodingKeys("secondsLeft"))
        case .bankCheck(let data):
            try container.encode("bankCheck", forKey: CodingKeys("kind"))
            try container.encode(data.chrome, forKey: CodingKeys("chrome"))
            try container.encode(data.title, forKey: CodingKeys("title"))
            try container.encode(data.support, forKey: CodingKeys("support"))
            try container.encode(data.pageLabel, forKey: CodingKeys("pageLabel"))
            try container.encode(data.cancelLabel, forKey: CodingKeys("cancelLabel"))
        case .done(let data):
            try container.encode("done", forKey: CodingKeys("kind"))
            try container.encode(data.status, forKey: CodingKeys("status"))
            try container.encode(data.chrome, forKey: CodingKeys("chrome"))
            try container.encode(data.title, forKey: CodingKeys("title"))
            try container.encode(data.body, forKey: CodingKeys("body"))
            try container.encode(data.rows, forKey: CodingKeys("rows"))
            try container.encode(data.providerSaidLabel, forKey: CodingKeys("providerSaidLabel"))
            try container.encode(data.providerReason, forKey: CodingKeys("providerReason"))
            try container.encode(data.supportText, forKey: CodingKeys("supportText"))
            try container.encode(data.accent, forKey: CodingKeys("accent"))
            try container.encode(data.primary, forKey: CodingKeys("primary"))
            try container.encode(data.secondary, forKey: CodingKeys("secondary"))
            try container.encode(data.autoClose, forKey: CodingKeys("autoClose"))
            try container.encode(data.isFinal, forKey: CodingKeys("isFinal"))
        }
    }
}


/// The app's look, handed to the native sheet (Compose Material 3 Expressive
/// on Android, SwiftUI on iOS).
public struct SheetTheme: Codable, Sendable {
    /// The seed colour as `#RRGGBB`.
    public let primary: String?
    /// Force dark or light. Absent, the system's setting decides.
    public let dark: Bool?

    private enum CodingKeys: String, CodingKey {
        case primary = "primary"
        case dark = "dark"
    }

    public init(primary: String?, dark: Bool?) {
        self.primary = primary
        self.dark = dark
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.primary = try container.decodeIfPresent(String.self, forKey: .primary)
        self.dark = try container.decodeIfPresent(Bool.self, forKey: .dark)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(primary, forKey: .primary)
        try container.encode(dark, forKey: .dark)
    }
}

/// "Stop waiting?": a dialog over the waiting page.
public struct StopDialog: Codable, Sendable {
    public let title: String
    public let body: String
    public let stopLabel: String
    public let keepLabel: String

    private enum CodingKeys: String, CodingKey {
        case title = "title"
        case body = "body"
        case stopLabel = "stopLabel"
        case keepLabel = "keepLabel"
    }

    public init(title: String, body: String, stopLabel: String, keepLabel: String) {
        self.title = title
        self.body = body
        self.stopLabel = stopLabel
        self.keepLabel = keepLabel
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.title = try container.decode(String.self, forKey: .title)
        self.body = try container.decode(String.self, forKey: .body)
        self.stopLabel = try container.decode(String.self, forKey: .stopLabel)
        self.keepLabel = try container.decode(String.self, forKey: .keepLabel)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(title, forKey: .title)
        try container.encode(body, forKey: .body)
        try container.encode(stopLabel, forKey: .stopLabel)
        try container.encode(keepLabel, forKey: .keepLabel)
    }
}

/// The 44dp tile at the start of a list row: a brand's colours and letters, a
/// glyph from the sheet's own set, an initial, or the rail's own icon (drawn
/// first when it is there).
public struct TileView: Codable, Sendable {
    /// `card`, `phone`, `calendar`, `clock`, `help`, `receipt`, `bookmark`.
    public let glyph: String?
    public let text: String?
    /// `#rrggbb`. Absent: the host's own tonal tile.
    public let background: String?
    public let foreground: String?
    public let iconUrl: String?

    private enum CodingKeys: String, CodingKey {
        case glyph = "glyph"
        case text = "text"
        case background = "background"
        case foreground = "foreground"
        case iconUrl = "iconUrl"
    }

    public init(glyph: String?, text: String?, background: String?, foreground: String?, iconUrl: String?) {
        self.glyph = glyph
        self.text = text
        self.background = background
        self.foreground = foreground
        self.iconUrl = iconUrl
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.glyph = try container.decodeIfPresent(String.self, forKey: .glyph)
        self.text = try container.decodeIfPresent(String.self, forKey: .text)
        self.background = try container.decodeIfPresent(String.self, forKey: .background)
        self.foreground = try container.decodeIfPresent(String.self, forKey: .foreground)
        self.iconUrl = try container.decodeIfPresent(String.self, forKey: .iconUrl)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(glyph, forKey: .glyph)
        try container.encode(text, forKey: .text)
        try container.encode(background, forKey: .background)
        try container.encode(foreground, forKey: .foreground)
        try container.encode(iconUrl, forKey: .iconUrl)
    }
}

/// What ends a row: nothing, a chevron, a "Change" or a switch.
public enum Trailing: Sendable {
    case none
    case change(TrailingChangeData)
    case `switch`(TrailingSwitchData)
}
public struct TrailingChangeData: Codable, Sendable {
    public let label: String
    /// Sent back as `Input::Change`.
    public let target: String
}

public struct TrailingSwitchData: Codable, Sendable {
    public let checked: Bool
    public let hint: String
}

// MARK: - Trailing Codable Implementation
extension Trailing: Codable {
    private struct CodingKeys: CodingKey {
        let stringValue: String
        var intValue: Int? { nil }
        init(_ stringValue: String) { self.stringValue = stringValue }
        init?(stringValue: String) { self.stringValue = stringValue }
        init?(intValue: Int) { nil }
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let tag = try container.decode(String.self, forKey: CodingKeys("kind"))
        switch tag {
        case "none":
            self = .none
        case "change":
            let labelValue = try container.decode(String.self, forKey: CodingKeys("label"))
            let targetValue = try container.decode(String.self, forKey: CodingKeys("target"))
            self = .change(TrailingChangeData(label: labelValue, target: targetValue))
        case "switch":
            let checkedValue = try container.decode(Bool.self, forKey: CodingKeys("checked"))
            let hintValue = try container.decode(String.self, forKey: CodingKeys("hint"))
            self = .`switch`(TrailingSwitchData(checked: checkedValue, hint: hintValue))
        default:
            throw DecodingError.dataCorrupted(DecodingError.Context(codingPath: decoder.codingPath, debugDescription: "Unknown variant \(tag)"))
        }
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .none:
            try container.encode("none", forKey: CodingKeys("kind"))
        case .change(let data):
            try container.encode("change", forKey: CodingKeys("kind"))
            try container.encode(data.label, forKey: CodingKeys("label"))
            try container.encode(data.target, forKey: CodingKeys("target"))
        case .`switch`(let data):
            try container.encode("switch", forKey: CodingKeys("kind"))
            try container.encode(data.checked, forKey: CodingKeys("checked"))
            try container.encode(data.hint, forKey: CodingKeys("hint"))
        }
    }
}


public enum Unsupported: String, Codable, Sendable {
    /// Not allowed by `allowed_methods`.
    case notAllowed = "notAllowed"
    /// A redirect rail (it needs a browser) or a flow this core does not know.
    case needsBrowser = "needsBrowser"
    /// Reserved: no field kind is unrenderable any more (an unknown kind is
    /// drawn as text). Kept so the serialised vocabulary does not shrink.
    case unrenderableField = "unrenderableField"
}

public struct UnsupportedMethodView: Codable, Sendable {
    public let code: String
    public let label: String
    public let reason: Unsupported
    public let text: String

    private enum CodingKeys: String, CodingKey {
        case code = "code"
        case label = "label"
        case reason = "reason"
        case text = "text"
    }

    public init(code: String, label: String, reason: Unsupported, text: String) {
        self.code = code
        self.label = label
        self.reason = reason
        self.text = text
    }

    public init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        self.code = try container.decode(String.self, forKey: .code)
        self.label = try container.decode(String.self, forKey: .label)
        self.reason = try container.decode(Unsupported.self, forKey: .reason)
        self.text = try container.decode(String.self, forKey: .text)
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(code, forKey: .code)
        try container.encode(label, forKey: .label)
        try container.encode(reason, forKey: .reason)
        try container.encode(text, forKey: .text)
    }
}

