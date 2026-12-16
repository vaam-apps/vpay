import Tauri
import UIKit

/// One entry of the rails list.
struct SheetRail: Decodable {
  let code: String
  let label: String
}

struct SheetUnsupported: Decodable {
  let text: String
}

struct SheetRemember: Decodable {
  let label: String
  let warning: String
  let checked: Bool
}

/// A view the Rust core produced (`vpay-checkout-core`'s `View`). Every string
/// arrives resolved: this code owns no wording, validates nothing and calls no
/// API. D6: it logs nothing, so no phone number or secret can reach the console.
struct SheetView: Decodable {
  let kind: String
  let text: String?
  let title: String?
  let body: String?
  let closingNote: String?
  let closeLabel: String?
  let accent: String?
  let amountText: String?
  let description: String?
  let testModeText: String?
  let supportText: String?
  let logoBase64: String?
  let legend: String?
  let rails: [SheetRail]?
  let unsupported: [SheetUnsupported]?
  let noneText: String?
  let selectedRail: String?
  let phoneLabel: String?
  let phonePrefix: String?
  let phoneHint: String?
  let phone: String?
  let remember: SheetRemember?
  let payLabel: String?
  let problem: String?
  let providerSaidLabel: String?
  let providerReason: String?
  let doneLabel: String?
}

/// What the sheet sends back: `select`, `submit` or `close`.
struct SheetInput: Encodable {
  let kind: String
  var rail: String?
  var phone: String?
  var remember: Bool?
}

/// The native checkout sheet: a `UISheetPresentationController` with detents
/// (full screen when asked), drawn from the core's views.
final class VpayCheckoutSheetController: UIViewController, UITextFieldDelegate {
  private let channel: Channel
  private let fullScreen: Bool
  private let onClosed: () -> Void
  private let scroll = UIScrollView()
  private let stack = UIStackView()
  private var finished = false
  private var closeSent = false
  private var selectedRail: String?
  private var phoneField: UITextField?
  private var rememberSwitch: UISwitch?

  init(channel: Channel, fullScreen: Bool, onClosed: @escaping () -> Void) {
    self.channel = channel
    self.fullScreen = fullScreen
    self.onClosed = onClosed
    super.init(nibName: nil, bundle: nil)
    if fullScreen {
      modalPresentationStyle = .fullScreen
    } else {
      modalPresentationStyle = .pageSheet
      if let sheet = sheetPresentationController {
        sheet.detents = [.medium(), .large()]
        sheet.prefersGrabberVisible = true
      }
    }
  }

  required init?(coder: NSCoder) { nil }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    scroll.translatesAutoresizingMaskIntoConstraints = false
    scroll.keyboardDismissMode = .interactive
    view.addSubview(scroll)
    stack.axis = .vertical
    stack.spacing = 8
    stack.translatesAutoresizingMaskIntoConstraints = false
    scroll.addSubview(stack)
    NSLayoutConstraint.activate([
      scroll.topAnchor.constraint(equalTo: view.topAnchor),
      scroll.bottomAnchor.constraint(equalTo: view.bottomAnchor),
      scroll.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      scroll.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      stack.topAnchor.constraint(equalTo: scroll.contentLayoutGuide.topAnchor, constant: 24),
      stack.bottomAnchor.constraint(equalTo: scroll.contentLayoutGuide.bottomAnchor, constant: -24),
      stack.leadingAnchor.constraint(equalTo: scroll.frameLayoutGuide.leadingAnchor, constant: 24),
      stack.trailingAnchor.constraint(equalTo: scroll.frameLayoutGuide.trailingAnchor, constant: -24),
    ])
  }

  /// Back-swipe, grabber drag and tap-outside all end here; none is an outcome.
  override func viewDidDisappear(_ animated: Bool) {
    super.viewDidDisappear(animated)
    if isBeingDismissed || presentingViewController == nil {
      if !finished { sendClose() }
      onClosed()
    }
  }

  func render(_ v: SheetView) {
    stack.arrangedSubviews.forEach {
      stack.removeArrangedSubview($0)
      $0.removeFromSuperview()
    }
    phoneField = nil
    rememberSwitch = nil
    let accent = color(v.accent)
    switch v.kind {
    case "loading", "confirming":
      let spinner = UIActivityIndicatorView(style: .large)
      spinner.startAnimating()
      stack.addArrangedSubview(spinner)
      stack.addArrangedSubview(label(v.text ?? "", .body, bold: false, center: true))
    case "waiting":
      let spinner = UIActivityIndicatorView(style: .large)
      spinner.color = accent
      spinner.startAnimating()
      stack.addArrangedSubview(spinner)
      stack.addArrangedSubview(label(v.title ?? "", .title2, bold: true, center: true))
      stack.addArrangedSubview(label(v.body ?? "", .body, bold: false, center: true))
      stack.addArrangedSubview(label(v.closingNote ?? "", .footnote, bold: false, center: true, dim: true))
      stack.addArrangedSubview(textButton(v.closeLabel ?? "", accent) { [weak self] in self?.dismiss(animated: true) })
    case "ready":
      renderReady(v, accent)
    case "done":
      finished = true
      stack.addArrangedSubview(label(v.title ?? "", .title2, bold: true, center: true))
      stack.addArrangedSubview(label(v.body ?? "", .body, bold: false, center: true))
      if let reason = v.providerReason {
        stack.addArrangedSubview(label(v.providerSaidLabel ?? "", .caption1, bold: true, center: false))
        stack.addArrangedSubview(label(reason, .callout, bold: false, center: false))
      }
      if let support = v.supportText {
        stack.addArrangedSubview(label(support, .caption1, bold: false, center: true, dim: true))
      }
      stack.addArrangedSubview(
        filledButton(v.doneLabel ?? "", accent) { [weak self] in self?.dismiss(animated: true) })
    default:
      break
    }
  }

  private func renderReady(_ v: SheetView, _ accent: UIColor) {
    if let b64 = v.logoBase64, let data = Data(base64Encoded: b64), let image = UIImage(data: data) {
      let imageView = UIImageView(image: image)
      imageView.contentMode = .scaleAspectFit
      imageView.heightAnchor.constraint(equalToConstant: 48).isActive = true
      imageView.isAccessibilityElement = false
      stack.addArrangedSubview(imageView)
    }
    stack.addArrangedSubview(label(v.title ?? "", .title2, bold: true, center: false))
    let amount = label(v.amountText ?? "", .largeTitle, bold: true, center: false)
    amount.textColor = accent
    stack.addArrangedSubview(amount)
    if let d = v.description { stack.addArrangedSubview(label(d, .subheadline, bold: false, center: false)) }
    if let t = v.testModeText {
      let l = label(t, .footnote, bold: false, center: false)
      l.textColor = .systemOrange
      stack.addArrangedSubview(l)
    }
    selectedRail = v.selectedRail
    let rails = v.rails ?? []
    if !rails.isEmpty {
      stack.addArrangedSubview(label(v.legend ?? "", .subheadline, bold: true, center: false))
      for rail in rails {
        let chosen = rail.code == selectedRail
        let button = UIButton(type: .system)
        var config = chosen ? UIButton.Configuration.filled() : UIButton.Configuration.bordered()
        config.title = rail.label
        config.baseBackgroundColor = chosen ? accent : nil
        config.baseForegroundColor = chosen ? .white : accent
        button.configuration = config
        button.accessibilityTraits = chosen ? [.button, .selected] : [.button]
        button.addAction(
          UIAction { [weak self] _ in
            self?.selectedRail = rail.code
            self?.send(SheetInput(kind: "select", rail: rail.code))
          }, for: .touchUpInside)
        stack.addArrangedSubview(button)
      }
    }
    for u in v.unsupported ?? [] {
      stack.addArrangedSubview(label(u.text, .footnote, bold: false, center: false, dim: true))
    }
    if let none = v.noneText {
      let l = label(none, .callout, bold: false, center: false)
      l.textColor = .systemRed
      stack.addArrangedSubview(l)
    }
    if !rails.isEmpty {
      stack.addArrangedSubview(label(v.phoneLabel ?? "", .subheadline, bold: true, center: false))
      let row = UIStackView()
      row.axis = .horizontal
      row.spacing = 8
      row.addArrangedSubview(label(v.phonePrefix ?? "", .title3, bold: true, center: false))
      let field = UITextField()
      field.borderStyle = .roundedRect
      field.keyboardType = .phonePad
      field.textContentType = .telephoneNumber
      field.placeholder = v.phoneHint
      field.text = v.phone
      field.accessibilityLabel = v.phoneLabel
      field.heightAnchor.constraint(greaterThanOrEqualToConstant: 52).isActive = true
      phoneField = field
      row.addArrangedSubview(field)
      stack.addArrangedSubview(row)
    }
    if let p = v.problem {
      let l = label(p, .footnote, bold: false, center: false)
      l.textColor = .systemRed
      stack.addArrangedSubview(l)
    }
    if let r = v.remember, !rails.isEmpty {
      let row = UIStackView()
      row.axis = .horizontal
      row.spacing = 8
      row.addArrangedSubview(label(r.label, .subheadline, bold: false, center: false))
      let toggle = UISwitch()
      toggle.isOn = r.checked
      toggle.onTintColor = accent
      rememberSwitch = toggle
      row.addArrangedSubview(toggle)
      stack.addArrangedSubview(row)
      stack.addArrangedSubview(label(r.warning, .caption2, bold: false, center: false, dim: true))
    }
    if !rails.isEmpty {
      stack.addArrangedSubview(
        filledButton(v.payLabel ?? "", accent) { [weak self] in
          guard let self else { return }
          self.send(
            SheetInput(
              kind: "submit", rail: self.selectedRail ?? "", phone: self.phoneField?.text ?? "",
              remember: self.rememberSwitch?.isOn ?? false))
        })
    }
    stack.addArrangedSubview(textButton(v.closeLabel ?? "", accent) { [weak self] in self?.dismiss(animated: true) })
    if let s = v.supportText {
      stack.addArrangedSubview(label(s, .caption1, bold: false, center: true, dim: true))
    }
  }

  // MARK: helpers

  private func send(_ input: SheetInput) {
    try? channel.send(input)
  }

  private func sendClose() {
    if closeSent { return }
    closeSent = true
    send(SheetInput(kind: "close"))
  }

  private func color(_ hex: String?) -> UIColor {
    guard let hex, hex.hasPrefix("#"), hex.count == 7, let value = Int(hex.dropFirst(), radix: 16) else {
      return .systemBlue
    }
    return UIColor(
      red: CGFloat((value >> 16) & 0xFF) / 255, green: CGFloat((value >> 8) & 0xFF) / 255,
      blue: CGFloat(value & 0xFF) / 255, alpha: 1)
  }

  private func label(
    _ text: String, _ style: UIFont.TextStyle, bold: Bool, center: Bool, dim: Bool = false
  ) -> UILabel {
    let l = UILabel()
    l.text = text
    l.numberOfLines = 0
    l.adjustsFontForContentSizeCategory = true
    let base = UIFont.preferredFont(forTextStyle: style)
    l.font = bold ? UIFont.boldSystemFont(ofSize: base.pointSize) : base
    l.textAlignment = center ? .center : .natural
    if dim { l.alpha = 0.7 }
    return l
  }

  private func filledButton(_ title: String, _ accent: UIColor, _ action: @escaping () -> Void) -> UIButton {
    let b = UIButton(type: .system)
    var config = UIButton.Configuration.filled()
    config.title = title
    config.baseBackgroundColor = accent
    config.baseForegroundColor = .white
    config.cornerStyle = .large
    b.configuration = config
    b.heightAnchor.constraint(greaterThanOrEqualToConstant: 52).isActive = true
    b.addAction(UIAction { _ in action() }, for: .touchUpInside)
    return b
  }

  private func textButton(_ title: String, _ accent: UIColor, _ action: @escaping () -> Void) -> UIButton {
    let b = UIButton(type: .system)
    var config = UIButton.Configuration.plain()
    config.title = title
    config.baseForegroundColor = accent
    b.configuration = config
    b.heightAnchor.constraint(greaterThanOrEqualToConstant: 44).isActive = true
    b.addAction(UIAction { _ in action() }, for: .touchUpInside)
    return b
  }
}
