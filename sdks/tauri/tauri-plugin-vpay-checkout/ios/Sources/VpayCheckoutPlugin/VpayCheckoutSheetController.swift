import SwiftUI
import Tauri
import UIKit

/// A method on the choice page.
struct SheetMethod: Decodable {
  let code: String
  let label: String
  let iconUrl: String?
  let kind: String
}

struct SheetUnsupported: Decodable {
  let text: String
}

struct SheetRemember: Decodable {
  let label: String
  let warning: String
  let checked: Bool
}

/// The one field of a field page.
struct SheetField: Decodable {
  let name: String
  let kind: String
  let label: String
  let hint: String
  let prefix: String?
  let value: String
  let error: String?
}

struct SheetLine: Decodable {
  let label: String
  let value: String
}

/// A view the Rust core produced (`vpay-checkout-core`'s `View`): `loading`,
/// `chooseMethod`, `field`, `review`, `confirming`, `waiting` or `done`. Every
/// string arrives resolved: this code owns no wording, validates nothing and
/// calls no API. D6: it logs nothing, so no phone number, card detail or secret
/// can reach the console.
struct SheetView: Decodable {
  let kind: String
  let text: String?
  let title: String?
  let body: String?
  let amountText: String?
  let description: String?
  let testModeText: String?
  let supportText: String?
  let accent: String?
  let logoBase64: String?
  // chooseMethod
  let legend: String?
  let methods: [SheetMethod]?
  let unsupported: [SheetUnsupported]?
  let noneText: String?
  let closeLabel: String?
  // field and review
  let method: SheetMethod?
  let index: Int?
  let total: Int?
  let stepText: String?
  let field: SheetField?
  let remember: SheetRemember?
  let nextLabel: String?
  let backLabel: String?
  let cancelLabel: String?
  let reviewTitle: String?
  let lines: [SheetLine]?
  let problem: String?
  let payLabel: String?
  // waiting
  let closingNote: String?
  // done
  let status: String?
  let providerSaidLabel: String?
  let providerReason: String?
  let doneLabel: String?
  let autoClose: Bool?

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
    case "review": return 100
    case "confirming": return 200
    case "waiting": return 201
    default: return 300
    }
  }
}

/// What the sheet sends back: `selectMethod`, `setField`, `setRemember`,
/// `next`, `back`, `pay` or `cancel`.
struct SheetInput: Encodable {
  let kind: String
  var code: String?
  var value: String?
  var remember: Bool?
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
final class VpayCheckoutSheetController: UIViewController {
  private let channel: Channel
  private let fullScreen: Bool
  private let theme: SheetThemeArgs?
  private let allowInsecure: Bool
  private let onClosed: (VpayCheckoutSheetController) -> Void
  private let model = SheetModel()
  private var host: UIHostingController<CheckoutRoot>?
  private(set) var finished = false
  private var closeSent = false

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
        sheet.detents = [.medium(), .large()]
        sheet.prefersGrabberVisible = true
        if #available(iOS 16.0, *) {
          sheet.preferredCornerRadius = 32
        }
        sheet.prefersScrollingExpandsWhenScrolledToEdge = false
      }
    }
    if let dark = theme?.dark {
      overrideUserInterfaceStyle = dark ? .dark : .light
    }
  }

  required init?(coder: NSCoder) { nil }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    let actions = SheetActions(
      selectMethod: { [weak self] code in self?.send(SheetInput(kind: "selectMethod", code: code)) },
      setField: { [weak self] value in self?.send(SheetInput(kind: "setField", value: value)) },
      setRemember: { [weak self] on in self?.send(SheetInput(kind: "setRemember", remember: on)) },
      next: { [weak self] in self?.send(SheetInput(kind: "next")) },
      back: { [weak self] in self?.send(SheetInput(kind: "back")) },
      pay: { [weak self] in self?.send(SheetInput(kind: "pay")) },
      cancel: { [weak self] in self?.send(SheetInput(kind: "cancel")) },
      dismiss: { [weak self] in self?.dismiss(animated: true) }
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
  }

  /// A swipe down, a tap outside and the system dismissal all end here; none
  /// is an outcome, and each is one `cancel`.
  override func viewDidDisappear(_ animated: Bool) {
    super.viewDidDisappear(animated)
    if isBeingDismissed || presentingViewController == nil {
      if !finished { sendCancel() }
      onClosed(self)
    }
  }

  /// Draws one view the core produced.
  func render(_ v: SheetView) {
    if v.kind == "done" {
      finished = true
      if v.autoClose == true {
        dismiss(animated: true)
        return
      }
    }
    if let previous = model.view {
      model.forward = v.order >= previous.order
    }
    // A field or review page asks for room for the keyboard.
    if v.kind == "field", let sheet = sheetPresentationController {
      sheet.animateChanges { sheet.selectedDetentIdentifier = .large }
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

  private func sendCancel() {
    if closeSent { return }
    closeSent = true
    try? channel.send(SheetInput(kind: "cancel"))
  }
}
