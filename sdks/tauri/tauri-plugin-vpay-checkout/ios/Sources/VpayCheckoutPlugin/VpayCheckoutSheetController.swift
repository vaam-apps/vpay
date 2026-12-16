import SwiftUI
import Tauri
import UIKit

/// The 44pt tile at the start of a row: brand colours and letters, a glyph, an
/// initial or the rail's own icon.
struct SheetTile: Decodable {
  let glyph: String?
  let text: String?
  let background: String?
  let foreground: String?
  let iconUrl: String?
}

/// A method on the choice page.
struct SheetMethod: Decodable {
  let code: String
  let label: String
  let subtitle: String?
  let iconUrl: String?
  let kind: String
  let tile: SheetTile?
}

struct SheetUnsupported: Decodable {
  let text: String
}

/// The order strip every page after the first read carries.
struct SheetChrome: Decodable {
  let merchant: String
  let initial: String
  let item: String?
  let amountText: String
  let accent: String?
  let logoBase64: String?
  let backLabel: String
  let closeLabel: String
}

/// What ends a row: nothing, a "Change" (`kind` is `change`) or a switch.
struct SheetTrailing: Decodable {
  let kind: String
  let label: String?
  let target: String?
  let checked: Bool?
  let hint: String?
}

struct SheetRow: Decodable {
  let tile: SheetTile?
  let label: String
  let value: String
  let trailing: SheetTrailing
}

struct SheetFlag: Decodable {
  let layout: String
  let colors: [String]
  let weights: [Int]
  let star: Bool
}

struct SheetCountry: Decodable {
  let region: String
  let name: String
  let dial: String
  let flag: SheetFlag
  let selected: Bool
}

struct SheetCell: Decodable {
  let text: String
  let active: Bool
}

struct SheetBrand: Decodable {
  let code: String
  let label: String
  let mark: String
}

/// How a field is drawn: `phone`, `card`, `cells` or `text`. The core decided
/// what it holds.
struct SheetInputSpec: Decodable {
  let style: String
  let region: String?
  let dial: String?
  let flag: SheetFlag?
  let canChoose: Bool?
  let buttonLabel: String?
  let brand: SheetBrand?
  let cells: [SheetCell]?
  let separator: String?
  let masked: Bool?
}

struct SheetHelper: Decodable {
  let text: String
  let ok: Bool
}

/// The one field of a field page.
struct SheetField: Decodable {
  let name: String
  let kind: String
  let label: String
  let hint: String
  let value: String
  let maxLen: Int?
  let error: String?
  let helper: SheetHelper?
  let input: SheetInputSpec
}

struct SheetStop: Decodable {
  let title: String
  let body: String
  let stopLabel: String
  let keepLabel: String
}

struct SheetAction: Decodable {
  let label: String
  let action: String
}

/// A view the Rust core produced (`vpay-checkout-core`'s `View`): `loading`,
/// `chooseMethod`, `field`, `country`, `review`, `confirming`, `waiting`,
/// `bankCheck` or `done`. Every string arrives resolved: this code owns no
/// wording, validates nothing, formats nothing and calls no API. D6: it logs
/// nothing, so no phone number, card detail or secret can reach the console.
struct SheetView: Decodable {
  let kind: String
  let text: String?
  let chrome: SheetChrome?
  let back: Bool?
  let title: String?
  let support: String?
  let body: String?
  // chooseMethod
  let methods: [SheetMethod]?
  let unsupported: [SheetUnsupported]?
  let noneText: String?
  // field
  let method: SheetMethod?
  let index: Int?
  let total: Int?
  let field: SheetField?
  let nextLabel: String?
  // country
  let searchLabel: String?
  let query: String?
  let countries: [SheetCountry]?
  // review, waiting and done
  let rows: [SheetRow]?
  let problem: String?
  let payLabel: String?
  let cancelLabel: String?
  let stop: SheetStop?
  let secondsLeft: Int?
  let pageLabel: String?
  let status: String?
  let providerSaidLabel: String?
  let providerReason: String?
  let supportText: String?
  let accent: String?
  let primary: SheetAction?
  let secondary: SheetAction?
  let autoClose: Bool?
  /// The core has said its last word: Done and Close close the sheet here.
  let isFinal: Bool?

  /// Identifies the page: a redraw of the same page keeps it, a new page changes it.
  var key: String {
    switch kind {
    case "field": return "field:\(method?.code ?? ""):\(index ?? 0)"
    default: return kind
    }
  }

  /// Where the page sits in the flow, so a transition knows forward from back.
  var order: Int {
    switch kind {
    case "loading": return 0
    case "chooseMethod": return 1
    case "field": return 1 + (index ?? 1)
    case "country": return 50
    case "review": return 100
    case "confirming": return 200
    case "waiting": return 201
    case "bankCheck": return 202
    default: return 300
    }
  }
}

/// What the sheet sends back: `selectMethod`, `setField`, `setRemember`,
/// `openCountries`, `searchCountries`, `pickCountry`, `change`, `next`, `back`,
/// `pay`, `cancel`, `close`, `tick`, `keepWaiting`, `stopWaiting`, `tryAgain` or
/// `otherMethod`.
struct SheetInput: Encodable {
  let kind: String
  var code: String?
  var value: String?
  var remember: Bool?
  var query: String?
  var region: String?
  var target: String?
}

/// The app's look as the Rust side sends it.
struct SheetThemeArgs: Decodable {
  let primary: String?
  let dark: Bool?
}

/// What SwiftUI observes.
final class SheetModel: ObservableObject {
  @Published var view: SheetView?
  /// Whether the last change moved forward through the flow.
  @Published var forward = true
}

/// The native checkout sheet: a `UISheetPresentationController` with detents
/// (full screen when asked) hosting a SwiftUI flow drawn from the core's views.
final class VpayCheckoutSheetController: UIViewController, UIAdaptivePresentationControllerDelegate {
  private let channel: Channel
  private let fullScreen: Bool
  private let theme: SheetThemeArgs?
  private let allowInsecure: Bool
  private let onClosed: (VpayCheckoutSheetController) -> Void
  private let model = SheetModel()
  private var host: UIHostingController<CheckoutRoot>?
  private(set) var finished = false
  private var closeSent = false
  private var ticker: Timer?

  init(
    channel: Channel, fullScreen: Bool, theme: SheetThemeArgs?, allowInsecure: Bool,
    onClosed: @escaping (VpayCheckoutSheetController) -> Void
  ) {
    self.channel = channel
    self.fullScreen = fullScreen
    self.theme = theme
    self.allowInsecure = allowInsecure
    self.onClosed = onClosed
    super.init(nibName: nil, bundle: nil)
    if fullScreen {
      modalPresentationStyle = .fullScreen
    } else {
      modalPresentationStyle = .pageSheet
      if let sheet = sheetPresentationController {
        // The design's sheet is as tall as the screen allows on every page.
        sheet.detents = [.large()]
        sheet.prefersGrabberVisible = true
        if #available(iOS 16.0, *) {
          sheet.preferredCornerRadius = 28
        }
        sheet.prefersScrollingExpandsWhenScrolledToEdge = false
      }
    }
    if let dark = theme?.dark {
      overrideUserInterfaceStyle = dark ? .dark : .light
    }
    // A swipe down is never silent: it asks the core ("Stop waiting?" once a
    // request is on the payer's phone) instead of closing under it.
    isModalInPresentation = true
  }

  override func viewWillAppear(_ animated: Bool) {
    super.viewWillAppear(animated)
    presentationController?.delegate = self
  }

  func presentationControllerDidAttemptToDismiss(_ presentationController: UIPresentationController) {
    send(SheetInput(kind: "cancel"))
  }

  required init?(coder: NSCoder) { nil }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    let actions = SheetActions(
      selectMethod: { [weak self] code in self?.send(SheetInput(kind: "selectMethod", code: code)) },
      setField: { [weak self] value in self?.send(SheetInput(kind: "setField", value: value)) },
      setRemember: { [weak self] on in self?.send(SheetInput(kind: "setRemember", remember: on)) },
      openCountries: { [weak self] in self?.send(SheetInput(kind: "openCountries")) },
      searchCountries: { [weak self] q in self?.send(SheetInput(kind: "searchCountries", query: q)) },
      pickCountry: { [weak self] r in self?.send(SheetInput(kind: "pickCountry", region: r)) },
      change: { [weak self] t in self?.send(SheetInput(kind: "change", target: t)) },
      next: { [weak self] in self?.send(SheetInput(kind: "next")) },
      back: { [weak self] in self?.send(SheetInput(kind: "back")) },
      pay: { [weak self] in self?.send(SheetInput(kind: "pay")) },
      cancel: { [weak self] in self?.send(SheetInput(kind: "cancel")) },
      keepWaiting: { [weak self] in self?.send(SheetInput(kind: "keepWaiting")) },
      stopWaiting: { [weak self] in self?.send(SheetInput(kind: "stopWaiting")) },
      tryAgain: { [weak self] in self?.send(SheetInput(kind: "tryAgain")) },
      otherMethod: { [weak self] in self?.send(SheetInput(kind: "otherMethod")) },
      leave: { [weak self] in self?.leave() }
    )
    let root = CheckoutRoot(
      model: model, actions: actions, seedHex: theme?.primary, allowInsecure: allowInsecure)
    let hosting = UIHostingController(rootView: root)
    hosting.view.backgroundColor = .clear
    addChild(hosting)
    hosting.view.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(hosting.view)
    NSLayoutConstraint.activate([
      hosting.view.topAnchor.constraint(equalTo: view.topAnchor),
      hosting.view.bottomAnchor.constraint(equalTo: view.bottomAnchor),
      hosting.view.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      hosting.view.trailingAnchor.constraint(equalTo: view.trailingAnchor),
    ])
    hosting.didMove(toParent: self)
    host = hosting
    // One second at a time while the payer waits: a local redraw of the time
    // left, no network.
    ticker = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
      guard let self, !self.finished, self.model.view?.kind == "waiting" else { return }
      self.send(SheetInput(kind: "tick"))
    }
  }

  /// A swipe down, a tap outside and the system dismissal all end here; none
  /// is an outcome, and each is one `cancel`.
  override func viewDidDisappear(_ animated: Bool) {
    super.viewDidDisappear(animated)
    if isBeingDismissed || presentingViewController == nil {
      ticker?.invalidate()
      if !finished { sendClose() }
      onClosed(self)
    }
  }

  /// Draws one view the core produced.
  func render(_ v: SheetView) {
    if v.kind == "done" {
      // A payment that was not paid leaves the core open for Try again.
      finished = v.isFinal ?? true
      if v.autoClose == true {
        dismiss(animated: true)
        return
      }
    }
    if let previous = model.view {
      model.forward = v.order >= previous.order
    }
    model.view = v
  }

  func dismissNow() {
    finished = true
    dismiss(animated: true)
  }

  private func send(_ input: SheetInput) {
    // After the result page nothing is listening.
    if finished { return }
    try? channel.send(input)
  }

  /// The sheet is gone: the core must not wait for a payer who left.
  private func sendClose() {
    if closeSent { return }
    closeSent = true
    try? channel.send(SheetInput(kind: "close"))
  }

  /// The result page's own close: ends the core if it is still open, then the sheet.
  func leave() {
    sendClose()
    finished = true
    dismiss(animated: true)
  }
}
