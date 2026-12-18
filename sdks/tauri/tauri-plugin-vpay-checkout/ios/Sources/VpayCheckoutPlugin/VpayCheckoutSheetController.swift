import SwiftUI
import Tauri
import UIKit

// What the Rust core hands the sheet is `Screen` and what the sheet sends back
// is `Input`. Both, and every type they name, are generated from the Rust ones
// (`Generated/WireTypes.swift`, written by `cargo xtask gen-tauri-wire-types`): nothing
// here validates, formats, words or decides, calls no API, and (D6) logs
// nothing, so no phone number, card detail or secret can reach the console.
// What follows is the thin hand-written layer over them: which page is which.

extension Screen {
  /// Identifies the page: a redraw of the same page keeps it, a new page changes it.
  var key: String {
    switch self {
    case .loading: return "loading"
    case .chooseMethod: return "chooseMethod"
    case .field(let d): return "field:\(d.method.code):\(d.index)"
    case .country: return "country"
    case .review: return "review"
    case .confirming: return "confirming"
    case .waiting: return "waiting"
    case .bankCheck: return "bankCheck"
    case .done: return "done"
    }
  }

  /// Where the page sits in the flow, so a transition knows forward from back.
  var order: Int {
    switch self {
    case .loading: return 0
    case .chooseMethod: return 1
    case .field(let d): return 1 + Int(d.index)
    case .country: return 50
    case .review: return 100
    case .confirming: return 200
    case .waiting: return 201
    case .bankCheck: return 202
    case .done: return 300
    }
  }

  /// The order strip every page after the first read carries.
  var chrome: Chrome? {
    switch self {
    case .loading: return nil
    case .chooseMethod(let d): return d.chrome
    case .field(let d): return d.chrome
    case .country(let d): return d.chrome
    case .review(let d): return d.chrome
    case .confirming(let d): return d.chrome
    case .waiting(let d): return d.chrome
    case .bankCheck(let d): return d.chrome
    case .done(let d): return d.chrome
    }
  }

  /// The accent the page carries: its strip's, else the result page's own.
  var accent: String? {
    if let strip = chrome?.accent { return strip }
    if case .done(let d) = self { return d.accent }
    return nil
  }

  /// "Stop waiting?", over the waiting page.
  var stop: StopDialog? {
    if case .waiting(let d) = self { return d.stop }
    return nil
  }

  var isWaiting: Bool {
    if case .waiting = self { return true }
    return false
  }
}

/// What SwiftUI observes.
final class SheetModel: ObservableObject {
  @Published var view: Screen?
  /// Whether the last change moved forward through the flow.
  @Published var forward = true
}

/// The native checkout sheet: a `UISheetPresentationController` with detents
/// (full screen when asked) hosting a SwiftUI flow drawn from the core's views.
final class VpayCheckoutSheetController: UIViewController, UIAdaptivePresentationControllerDelegate {
  private let channel: Channel
  private let fullScreen: Bool
  private let theme: SheetTheme?
  private let allowInsecure: Bool
  private let onClosed: (VpayCheckoutSheetController) -> Void
  private let model = SheetModel()
  private var host: UIHostingController<CheckoutRoot>?
  private(set) var finished = false
  private var closeSent = false
  private var ticker: Timer?

  init(
    channel: Channel, fullScreen: Bool, theme: SheetTheme?, allowInsecure: Bool,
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
    send(.cancel)
  }

  required init?(coder: NSCoder) { nil }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    let actions = SheetActions(
      selectMethod: { [weak self] code in self?.send(.selectMethod(InputSelectMethodData(code: code))) },
      setField: { [weak self] value in self?.send(.setField(InputSetFieldData(value: value))) },
      setRemember: { [weak self] on in self?.send(.setRemember(InputSetRememberData(remember: on))) },
      openCountries: { [weak self] in self?.send(.openCountries) },
      searchCountries: { [weak self] q in self?.send(.searchCountries(InputSearchCountriesData(query: q))) },
      pickCountry: { [weak self] r in self?.send(.pickCountry(InputPickCountryData(region: r))) },
      change: { [weak self] t in self?.send(.change(InputChangeData(target: t))) },
      next: { [weak self] in self?.send(.next) },
      back: { [weak self] in self?.send(.back) },
      pay: { [weak self] in self?.send(.pay) },
      cancel: { [weak self] in self?.send(.cancel) },
      keepWaiting: { [weak self] in self?.send(.keepWaiting) },
      stopWaiting: { [weak self] in self?.send(.stopWaiting) },
      tryAgain: { [weak self] in self?.send(.tryAgain) },
      otherMethod: { [weak self] in self?.send(.otherMethod) },
      bankPage: { [weak self] url in self?.send(.bankPage(InputBankPageData(url: url))) },
      bankReturned: { [weak self] in self?.send(.bankReturned) },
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
      guard let self, !self.finished, self.model.view?.isWaiting == true else { return }
      self.send(.tick)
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
  func render(_ v: Screen) {
    if case .done(let done) = v {
      // A payment that was not paid leaves the core open for Try again.
      finished = done.isFinal
      if done.autoClose {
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

  private func send(_ input: Input) {
    // After the result page nothing is listening.
    if finished { return }
    try? channel.send(input)
  }

  /// The sheet is gone: the core must not wait for a payer who left.
  private func sendClose() {
    if closeSent { return }
    closeSent = true
    try? channel.send(Input.close)
  }

  /// The result page's own close: ends the core if it is still open, then the sheet.
  func leave() {
    sendClose()
    finished = true
    dismiss(animated: true)
  }
}
