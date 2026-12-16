import SwiftUI
import UIKit

/// Everything a tap can do. Each maps to one input of the core, or closes the sheet.
struct SheetActions {
  let selectMethod: (String) -> Void
  let setField: (String) -> Void
  let setRemember: (Bool) -> Void
  let next: () -> Void
  let back: () -> Void
  let pay: () -> Void
  let cancel: () -> Void
  let dismiss: () -> Void
}

private let defaultSeed = Color(red: 0x3B / 255, green: 0x5B / 255, blue: 0xDB / 255)

private func colorFrom(_ hex: String?) -> Color? {
  guard let hex, hex.hasPrefix("#"), hex.count == 7, let value = Int(hex.dropFirst(), radix: 16)
  else { return nil }
  return Color(
    red: Double((value >> 16) & 0xFF) / 255, green: Double((value >> 8) & 0xFF) / 255,
    blue: Double(value & 0xFF) / 255)
}

/// The payment-method icons vpay serves: fetched once, held in memory, bounded
/// (https only unless the demo opt-in is set, a size ceiling, short timeouts).
/// A failure is a placeholder on screen, never an error to the payer.
final class IconStore {
  static let shared = IconStore()
  private let cache = NSCache<NSString, UIImage>()
  private let session: URLSession = {
    let config = URLSessionConfiguration.ephemeral
    config.timeoutIntervalForRequest = 8
    config.httpCookieStorage = nil
    config.urlCredentialStorage = nil
    return URLSession(configuration: config)
  }()

  func cached(_ url: String?) -> UIImage? {
    url.flatMap { cache.object(forKey: $0 as NSString) }
  }

  func load(_ urlString: String, allowInsecure: Bool) async -> UIImage? {
    if let hit = cache.object(forKey: urlString as NSString) { return hit }
    guard let url = URL(string: urlString),
      url.scheme == "https" || (allowInsecure && url.scheme == "http")
    else { return nil }
    do {
      let (data, response) = try await session.data(from: url)
      guard (response as? HTTPURLResponse)?.statusCode == 200, data.count <= 256 * 1024,
        let image = UIImage(data: data)
      else { return nil }
      cache.setObject(image, forKey: urlString as NSString)
      return image
    } catch {
      return nil
    }
  }
}

struct MethodIcon: View {
  let method: SheetMethod
  let size: CGFloat
  let allowInsecure: Bool
  @State private var image: UIImage?

  var body: some View {
    Group {
      if let image = image ?? IconStore.shared.cached(method.iconUrl) {
        Image(uiImage: image).resizable().scaledToFit()
      } else {
        ZStack {
          Color.accentColor.opacity(0.15)
          Text(String(method.label.prefix(1)).uppercased())
            .font(.system(size: size * 0.42, weight: .bold, design: .rounded))
            .foregroundColor(.accentColor)
        }
      }
    }
    .frame(width: size, height: size)
    .clipShape(RoundedRectangle(cornerRadius: size * 0.3, style: .continuous))
    .accessibilityHidden(true)
    .task {
      if image == nil, let url = method.iconUrl {
        image = await IconStore.shared.load(url, allowInsecure: allowInsecure)
      }
    }
  }
}

/// The page that is showing, animated from one page to the next.
struct CheckoutRoot: View {
  @ObservedObject var model: SheetModel
  let actions: SheetActions
  let seedHex: String?
  let allowInsecure: Bool

  var body: some View {
    let accent = colorFrom(seedHex) ?? colorFrom(model.view?.accent) ?? defaultSeed
    ZStack {
      if let view = model.view {
        ScrollView {
          page(view)
            .padding(.horizontal, 24)
            .padding(.top, 20)
            .padding(.bottom, 24)
        }
        .id(view.key)
        .transition(
          .asymmetric(
            insertion: .move(edge: model.forward ? .trailing : .leading).combined(with: .opacity),
            removal: .move(edge: model.forward ? .leading : .trailing).combined(with: .opacity)))
      }
    }
    .animation(.spring(response: 0.42, dampingFraction: 0.86), value: model.view?.key)
    .tint(accent)
    .accentColor(accent)
  }

  @ViewBuilder
  private func page(_ v: SheetView) -> some View {
    switch v.kind {
    case "loading", "confirming": BusyPage(text: v.text ?? "")
    case "chooseMethod": ChoosePage(v: v, actions: actions, allowInsecure: allowInsecure)
    case "field": FieldPageView(v: v, actions: actions, allowInsecure: allowInsecure)
    case "review": ReviewPageView(v: v, actions: actions, allowInsecure: allowInsecure)
    case "waiting": WaitingPage(v: v, actions: actions)
    case "done": DonePage(v: v, actions: actions)
    default: EmptyView()
    }
  }
}

private struct BigButtonStyle: ButtonStyle {
  let prominent: Bool
  func makeBody(configuration: Configuration) -> some View {
    configuration.label
      .font(.headline)
      .frame(maxWidth: .infinity, minHeight: 56)
      .foregroundColor(prominent ? .white : .accentColor)
      .background(
        RoundedRectangle(cornerRadius: 20, style: .continuous)
          .fill(prominent ? Color.accentColor : Color.accentColor.opacity(0.12))
      )
      .scaleEffect(configuration.isPressed ? 0.97 : 1)
      .animation(.spring(response: 0.25, dampingFraction: 0.7), value: configuration.isPressed)
  }
}

private struct BusyPage: View {
  let text: String
  var body: some View {
    VStack(spacing: 16) {
      ProgressView().scaleEffect(1.6).padding(.top, 28)
      Text(text).font(.body).multilineTextAlignment(.center)
    }
    .frame(maxWidth: .infinity)
    .padding(.vertical, 24)
  }
}

private struct ChoosePage: View {
  let v: SheetView
  let actions: SheetActions
  let allowInsecure: Bool

  var body: some View {
    VStack(alignment: .leading, spacing: 10) {
      HStack {
        if let b64 = v.logoBase64, let data = Data(base64Encoded: b64), let img = UIImage(data: data) {
          Image(uiImage: img).resizable().scaledToFit().frame(height: 40)
        }
        Spacer()
        Button(action: actions.cancel) {
          Image(systemName: "xmark.circle.fill").font(.title2).foregroundColor(.secondary)
        }
        .accessibilityLabel(v.closeLabel ?? "")
      }
      Text(v.title ?? "").font(.subheadline).foregroundColor(.secondary)
      Text(v.amountText ?? "").font(.system(size: 36, weight: .bold, design: .rounded))
        .foregroundColor(.accentColor)
      if let d = v.description { Text(d).font(.body).foregroundColor(.secondary) }
      if let t = v.testModeText {
        Text(t).font(.footnote.weight(.semibold)).padding(8)
          .background(Color.orange.opacity(0.18)).clipShape(RoundedRectangle(cornerRadius: 10))
      }
      Text(v.legend ?? "").font(.title3.weight(.semibold)).padding(.top, 10)
        .accessibilityAddTraits(.isHeader)
      ForEach(v.methods ?? [], id: \.code) { m in
        Button { actions.selectMethod(m.code) } label: {
          HStack(spacing: 16) {
            MethodIcon(method: m, size: 56, allowInsecure: allowInsecure)
            Text(m.label).font(.title3.weight(.medium)).foregroundColor(.primary)
            Spacer()
            Image(systemName: "chevron.right").foregroundColor(.secondary)
          }
          .padding(16)
          .frame(maxWidth: .infinity, minHeight: 88)
          .background(
            RoundedRectangle(cornerRadius: 28, style: .continuous)
              .fill(Color(.secondarySystemBackground)))
        }
        .buttonStyle(.plain)
      }
      ForEach(Array((v.unsupported ?? []).enumerated()), id: \.offset) { _, u in
        Text(u.text).font(.subheadline).foregroundColor(.secondary)
      }
      if let none = v.noneText { Text(none).font(.body).foregroundColor(.red) }
      if let s = v.supportText {
        Text(s).font(.caption).foregroundColor(.secondary).frame(maxWidth: .infinity)
      }
    }
  }
}

private struct PageHeader: View {
  let method: SheetMethod?
  let backLabel: String
  let cancelLabel: String
  let actions: SheetActions
  let allowInsecure: Bool

  var body: some View {
    HStack(spacing: 10) {
      Button(action: actions.back) {
        Image(systemName: "chevron.left").font(.title3.weight(.semibold))
          .frame(width: 44, height: 44)
      }
      .accessibilityLabel(backLabel)
      if let m = method {
        MethodIcon(method: m, size: 32, allowInsecure: allowInsecure)
        Text(m.label).font(.headline).lineLimit(1)
      }
      Spacer()
      Button(action: actions.cancel) {
        Image(systemName: "xmark").font(.title3.weight(.semibold)).frame(width: 44, height: 44)
      }
      .accessibilityLabel(cancelLabel)
    }
  }
}

private func keyboard(for kind: String) -> UIKeyboardType {
  switch kind {
  case "phone": return .phonePad
  case "card_number", "expiry", "cvc": return .numberPad
  case "email": return .emailAddress
  default: return .default
  }
}

/// Digits and the separators a card or a phone number is typed with; the core reads the rest.
private func filtered(_ kind: String, _ text: String) -> String {
  let out: String
  switch kind {
  case "phone": out = String(text.filter { $0.isNumber || " +-.()".contains($0) })
  case "card_number": out = String(text.filter { $0.isNumber || $0 == " " || $0 == "-" })
  case "expiry": out = String(text.filter { $0.isNumber || $0 == "/" || $0 == " " })
  case "cvc": out = String(text.filter { $0.isNumber })
  default: out = text
  }
  return String(out.prefix(64))
}

private struct FieldPageView: View {
  let v: SheetView
  let actions: SheetActions
  let allowInsecure: Bool
  @State private var text: String
  @State private var remember: Bool
  @FocusState private var focused: Bool

  init(v: SheetView, actions: SheetActions, allowInsecure: Bool) {
    self.v = v
    self.actions = actions
    self.allowInsecure = allowInsecure
    _text = State(initialValue: v.field?.value ?? "")
    _remember = State(initialValue: v.remember?.checked ?? false)
  }

  var body: some View {
    let field = v.field
    VStack(alignment: .leading, spacing: 14) {
      PageHeader(
        method: v.method, backLabel: v.backLabel ?? "", cancelLabel: v.cancelLabel ?? "",
        actions: actions, allowInsecure: allowInsecure)
      if (v.total ?? 1) > 1 {
        Text(v.stepText ?? "").font(.subheadline.weight(.semibold)).foregroundColor(.accentColor)
        ProgressView(value: Double(v.index ?? 1), total: Double(max(v.total ?? 1, 1)))
      }
      Text(field?.label ?? "").font(.title.weight(.bold)).accessibilityAddTraits(.isHeader)
      HStack(spacing: 8) {
        if let prefix = field?.prefix { Text(prefix).font(.title2.weight(.semibold)) }
        TextField(field?.hint ?? "", text: $text)
          .font(.title2)
          .keyboardType(keyboard(for: field?.kind ?? "text"))
          .textInputAutocapitalization(.never)
          .disableAutocorrection(true)
          .submitLabel(.next)
          .focused($focused)
          .onSubmit { actions.next() }
          .onChange(of: text) { value in
            let cleaned = filtered(field?.kind ?? "text", value)
            if cleaned != value { text = cleaned }
            actions.setField(cleaned)
          }
      }
      .padding(16)
      .background(
        RoundedRectangle(cornerRadius: 20, style: .continuous)
          .stroke(field?.error == nil ? Color.secondary.opacity(0.5) : Color.red, lineWidth: 1.5))
      if let error = field?.error {
        Text(error).font(.footnote).foregroundColor(.red)
      }
      if let r = v.remember {
        Toggle(isOn: $remember) {
          Text(r.label).font(.body)
        }
        .onChange(of: remember) { actions.setRemember($0) }
        Text(r.warning).font(.caption).foregroundColor(.secondary)
      }
      HStack(spacing: 12) {
        Button(v.backLabel ?? "", action: actions.back).buttonStyle(BigButtonStyle(prominent: false))
        Button(v.nextLabel ?? "", action: actions.next).buttonStyle(BigButtonStyle(prominent: true))
          .layoutPriority(1)
      }
      .padding(.top, 6)
    }
    .onAppear { focused = true }
  }
}

private struct ReviewPageView: View {
  let v: SheetView
  let actions: SheetActions
  let allowInsecure: Bool

  var body: some View {
    VStack(alignment: .leading, spacing: 14) {
      PageHeader(
        method: v.method, backLabel: v.backLabel ?? "", cancelLabel: v.cancelLabel ?? "",
        actions: actions, allowInsecure: allowInsecure)
      Text(v.reviewTitle ?? "").font(.title.weight(.bold)).accessibilityAddTraits(.isHeader)
      VStack(alignment: .leading, spacing: 14) {
        ForEach(Array((v.lines ?? []).enumerated()), id: \.offset) { i, line in
          VStack(alignment: .leading, spacing: 2) {
            Text(line.label).font(.subheadline).foregroundColor(.secondary)
            Text(line.value)
              .font(i == 0 ? .system(size: 30, weight: .bold, design: .rounded) : .title3)
              .foregroundColor(i == 0 ? .accentColor : .primary)
          }
        }
      }
      .padding(20)
      .frame(maxWidth: .infinity, alignment: .leading)
      .background(
        RoundedRectangle(cornerRadius: 28, style: .continuous).fill(Color(.secondarySystemBackground)))
      if let p = v.problem {
        Text(p).font(.subheadline).foregroundColor(.red).padding(14)
          .frame(maxWidth: .infinity, alignment: .leading)
          .background(Color.red.opacity(0.12)).clipShape(RoundedRectangle(cornerRadius: 16))
      }
      Button(action: actions.pay) {
        Label(v.payLabel ?? "", systemImage: "lock.fill")
      }
      .buttonStyle(BigButtonStyle(prominent: true))
      Button(v.backLabel ?? "", action: actions.back).frame(maxWidth: .infinity)
    }
  }
}

private struct WaitingPage: View {
  let v: SheetView
  let actions: SheetActions
  @State private var pulse = false

  var body: some View {
    VStack(spacing: 14) {
      ZStack {
        Circle().fill(Color.accentColor.opacity(0.15)).frame(width: 132, height: 132)
          .scaleEffect(pulse ? 1.06 : 0.96)
        Image(systemName: "iphone.radiowaves.left.and.right").font(.system(size: 46))
          .foregroundColor(.accentColor)
      }
      .padding(.top, 16)
      .onAppear {
        withAnimation(.easeInOut(duration: 1.1).repeatForever(autoreverses: true)) { pulse = true }
      }
      ProgressView()
      Text(v.title ?? "").font(.title.weight(.bold)).accessibilityAddTraits(.isHeader)
      Text(v.body ?? "").font(.body).multilineTextAlignment(.center)
      Text(v.closingNote ?? "").font(.subheadline).foregroundColor(.secondary)
        .multilineTextAlignment(.center)
      Button(v.cancelLabel ?? "", action: actions.cancel)
        .buttonStyle(BigButtonStyle(prominent: false)).padding(.top, 8)
    }
    .frame(maxWidth: .infinity)
  }
}

private struct DonePage: View {
  let v: SheetView
  let actions: SheetActions
  @State private var shown = false

  private var symbol: (name: String, color: Color) {
    switch v.status {
    case "succeeded": return ("checkmark.circle.fill", .green)
    case "canceled", "dismissed": return ("xmark.circle.fill", .gray)
    default: return ("exclamationmark.triangle.fill", .red)
    }
  }

  var body: some View {
    VStack(spacing: 14) {
      Image(systemName: symbol.name).font(.system(size: 84)).foregroundColor(symbol.color)
        .scaleEffect(shown ? 1 : 0.3).opacity(shown ? 1 : 0)
        .padding(.top, 16)
        .onAppear {
          withAnimation(.spring(response: 0.5, dampingFraction: 0.55)) { shown = true }
        }
      Text(v.title ?? "").font(.title.weight(.bold)).multilineTextAlignment(.center)
        .accessibilityAddTraits(.isHeader)
      Text(v.body ?? "").font(.body).multilineTextAlignment(.center)
      if let reason = v.providerReason {
        VStack(alignment: .leading, spacing: 4) {
          Text(v.providerSaidLabel ?? "").font(.subheadline).foregroundColor(.secondary)
          Text(reason).font(.subheadline)
        }
        .padding(16).frame(maxWidth: .infinity, alignment: .leading)
        .background(
          RoundedRectangle(cornerRadius: 20, style: .continuous).fill(Color(.secondarySystemBackground)))
      }
      if let s = v.supportText { Text(s).font(.caption).foregroundColor(.secondary) }
      Button(v.doneLabel ?? "", action: actions.dismiss)
        .buttonStyle(BigButtonStyle(prominent: true)).padding(.top, 8)
    }
    .frame(maxWidth: .infinity)
  }
}
