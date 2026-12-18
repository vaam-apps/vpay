import SwiftUI
import UIKit

/// Everything a tap can do. Each maps to one input of the core, or closes the sheet.
struct SheetActions {
  let selectMethod: (String) -> Void
  let setField: (String) -> Void
  let setRemember: (Bool) -> Void
  let openCountries: () -> Void
  let searchCountries: (String) -> Void
  let pickCountry: (String) -> Void
  let change: (String) -> Void
  let next: () -> Void
  let back: () -> Void
  let pay: () -> Void
  /// The payer wants out: before Pay it leaves, while waiting the core asks "Stop waiting?".
  let cancel: () -> Void
  let keepWaiting: () -> Void
  let stopWaiting: () -> Void
  let tryAgain: () -> Void
  let otherMethod: () -> Void
  /// The bank's page started loading a URL: the core answers with the bar's host and path.
  let bankPage: (String) -> Void
  /// The bank's page reached the return URL: the core reads the payment's outcome.
  let bankReturned: () -> Void
  /// The result page's own close: ends the core if it is still open, then the sheet.
  let leave: () -> Void
}

private let defaultSeed = Color(red: 0x3B / 255, green: 0x5B / 255, blue: 0xDB / 255)
private let designSeed: (r: Double, g: Double, b: Double) = (165 / 255, 211 / 255, 149 / 255)

private func rgb(_ hex: String?) -> (r: Double, g: Double, b: Double)? {
  guard let hex, hex.hasPrefix("#"), hex.count == 7, let value = Int(hex.dropFirst(), radix: 16)
  else { return nil }
  return (
    Double((value >> 16) & 0xFF) / 255, Double((value >> 8) & 0xFF) / 255,
    Double(value & 0xFF) / 255
  )
}

private func colorFrom(_ hex: String?) -> Color? {
  guard let c = rgb(hex) else { return nil }
  return Color(red: c.r, green: c.g, blue: c.b)
}

/// The sheet's colours, grown from the host's accent. For the design's own
/// accent (`#a5d395`) the dark palette is exactly the approved mockups': a
/// surface is a share of the seed over an anchor solved so that the design's
/// seed lands on its colour, which keeps every other seed in its own hue.
struct SheetPalette {
  let sheet: Color
  let container: Color
  let high: Color
  let highest: Color
  let on: Color
  let variant: Color
  let accent: Color
  let onAccent: Color
  let strip: Color
  let errorTile: Color
  let errorGlyph: Color
  let dark: Bool

  init(seedHex: String?, dark: Bool) {
    let seed = rgb(seedHex) ?? (0x3B / 255, 0x5B / 255, 0xDB / 255)
    self.dark = dark
    func follow(_ target: Int, _ tint: Double) -> (Double, Double, Double) {
      let want = (
        Double((target >> 16) & 0xFF) / 255, Double((target >> 8) & 0xFF) / 255,
        Double(target & 0xFF) / 255
      )
      func anchor(_ w: Double, _ s: Double) -> Double { min(1, max(0, (w - tint * s) / (1 - tint))) }
      let a = (
        anchor(want.0, designSeed.r), anchor(want.1, designSeed.g), anchor(want.2, designSeed.b)
      )
      return (
        a.0 + (seed.r - a.0) * tint, a.1 + (seed.g - a.1) * tint, a.2 + (seed.b - a.2) * tint
      )
    }
    func color(_ c: (Double, Double, Double)) -> Color { Color(red: c.0, green: c.1, blue: c.2) }
    if dark {
      sheet = color(follow(0x171c15, 0.06))
      container = color(follow(0x1e241b, 0.07))
      high = color(follow(0x2e362a, 0.09))
      highest = color(follow(0x3d4738, 0.11))
      on = color(follow(0xe1e4da, 0.04))
      variant = color(follow(0xb9c1b1, 0.05))
      accent = Color(red: seed.r, green: seed.g, blue: seed.b)
      onAccent = Color(red: 0x11 / 255, green: 0x38 / 255, blue: 0x0b / 255)
      let s = follow(0x171c15, 0.06)
      strip = Color(
        red: s.0 + (seed.r - s.0) * 0.26, green: s.1 + (seed.g - s.1) * 0.26,
        blue: s.2 + (seed.b - s.2) * 0.26)
      errorTile = Color(red: 0x4a / 255, green: 0x1c / 255, blue: 0x19 / 255)
      errorGlyph = Color(red: 1, green: 0xda / 255, blue: 0xd6 / 255)
    } else {
      sheet = Color(UIColor.systemBackground)
      container = Color(UIColor.secondarySystemBackground)
      high = Color(UIColor.tertiarySystemBackground)
      highest = Color(UIColor.systemGray5)
      on = Color(UIColor.label)
      variant = Color(UIColor.secondaryLabel)
      accent = Color(red: seed.r, green: seed.g, blue: seed.b)
      onAccent = .white
      strip = Color(red: seed.r, green: seed.g, blue: seed.b).opacity(0.16)
      errorTile = Color(red: 1, green: 0xda / 255, blue: 0xd6 / 255)
      errorGlyph = Color(red: 0x41 / 255, green: 0, blue: 0x02 / 255)
    }
  }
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

// MARK: - the root

struct CheckoutRoot: View {
  @ObservedObject var model: SheetModel
  let actions: SheetActions
  let seedHex: String?
  let allowInsecure: Bool
  @Environment(\.colorScheme) private var scheme

  var body: some View {
    let seed = seedHex ?? model.view?.accent
    let palette = SheetPalette(seedHex: seed, dark: scheme == .dark)
    ZStack {
      palette.sheet.ignoresSafeArea()
      if let view = model.view {
        page(view, palette)
          .id(view.key)
          .transition(
            .asymmetric(
              insertion: .move(edge: model.forward ? .trailing : .leading).combined(with: .opacity),
              removal: .move(edge: model.forward ? .leading : .trailing).combined(with: .opacity)))
      }
      if let stop = model.view?.stop {
        StopDialogView(stop: stop, actions: actions, palette: palette)
      }
    }
    .animation(.spring(response: 0.42, dampingFraction: 0.86), value: model.view?.key)
    .tint(palette.accent)
    .accentColor(palette.accent)
    .foregroundColor(palette.on)
  }

  @ViewBuilder
  private func page(_ v: Screen, _ p: SheetPalette) -> some View {
    switch v {
    case .loading(let d): BusyPage(text: d.text, chrome: nil, palette: p, actions: actions)
    case .confirming(let d): BusyPage(text: d.text, chrome: d.chrome, palette: p, actions: actions)
    case .chooseMethod(let d): ChoosePage(v: d, actions: actions, palette: p, allowInsecure: allowInsecure)
    case .field(let d): FieldPageView(v: d, actions: actions, palette: p)
    case .country(let d): CountryPageView(v: d, actions: actions, palette: p)
    case .review(let d): ReviewPageView(v: d, actions: actions, palette: p, allowInsecure: allowInsecure)
    case .waiting(let d): WaitingPage(v: d, actions: actions, palette: p, allowInsecure: allowInsecure)
    case .bankCheck(let d): BankCheckPage(v: d, actions: actions, palette: p)
    case .done(let d): DonePage(v: d, actions: actions, palette: p, allowInsecure: allowInsecure)
    }
  }
}

// MARK: - the frame

/// Every page is this frame, in this order: the top bar (Back only when a
/// previous page exists, and Close), the order strip, the content (it scrolls
/// when it does not fit; what is left over is the flexible gap) and the bottom
/// actions.
private struct PageFrame<Content: View, Bottom: View>: View {
  let chrome: Chrome?
  let back: Bool
  let palette: SheetPalette
  let onBack: () -> Void
  let onClose: () -> Void
  let closeLabel: String
  let content: Content
  let bottom: Bottom

  init(
    chrome: Chrome?, back: Bool, palette: SheetPalette, onBack: @escaping () -> Void,
    onClose: @escaping () -> Void, closeLabel: String,
    @ViewBuilder content: () -> Content, @ViewBuilder bottom: () -> Bottom
  ) {
    self.chrome = chrome
    self.back = back
    self.palette = palette
    self.onBack = onBack
    self.onClose = onClose
    self.closeLabel = closeLabel
    self.content = content()
    self.bottom = bottom()
  }

  var body: some View {
    VStack(spacing: 0) {
      HStack {
        if back {
          CircleButton(symbol: "back", label: chrome?.backLabel ?? "", palette: palette, action: onBack)
        } else {
          Color.clear.frame(width: 48, height: 48)
        }
        Spacer()
        CircleButton(symbol: "close", label: closeLabel, palette: palette, action: onClose)
      }
      .frame(height: 48)
      if let chrome {
        OrderStrip(chrome: chrome, palette: palette).padding(.top, 12)
      }
      ScrollView {
        VStack(alignment: .leading, spacing: 0) { content }
          .frame(maxWidth: .infinity, alignment: .leading)
      }
      VStack(spacing: 8) { bottom }
    }
    .padding(.horizontal, 16)
    .padding(.bottom, 24)
  }
}

private struct CircleButton: View {
  let symbol: String
  let label: String
  let palette: SheetPalette
  let action: () -> Void

  var body: some View {
    Button(action: action) {
      FeatherIcon(name: symbol, size: 20, color: palette.on)
        .frame(width: 48, height: 48)
        .background(Circle().fill(palette.high))
    }
    .accessibilityLabel(label)
  }
}

private struct OrderStrip: View {
  let chrome: Chrome
  let palette: SheetPalette

  var body: some View {
    HStack(spacing: 12) {
      ZStack {
        RoundedRectangle(cornerRadius: 12).fill(palette.accent)
        if let data = chrome.logoBase64.flatMap({ Data(base64Encoded: $0) }),
          let image = UIImage(data: data)
        {
          Image(uiImage: image).resizable().scaledToFit().clipShape(RoundedRectangle(cornerRadius: 12))
        } else {
          Text(chrome.initial).font(.system(size: 18, weight: .bold)).foregroundColor(palette.onAccent)
        }
      }
      .frame(width: 40, height: 40)
      VStack(alignment: .leading, spacing: 0) {
        Text(chrome.merchant).font(.system(size: 15, weight: .medium)).lineLimit(1)
        if let item = chrome.item {
          Text(item).font(.system(size: 13)).foregroundColor(palette.variant).lineLimit(1)
        }
      }
      Spacer(minLength: 8)
      Text(chrome.amountText).font(.system(size: 20, weight: .semibold)).monospacedDigit().lineLimit(1)
    }
    .padding(.leading, 12).padding(.trailing, 16)
    .frame(height: 64)
    .background(RoundedRectangle(cornerRadius: 20).fill(palette.strip))
  }
}

private struct Heading: View {
  let title: String
  var support: String?
  var status: String?
  let palette: SheetPalette

  var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      if let status {
        StatusTile(kind: status, palette: palette).padding(.bottom, 16)
      }
      Text(title).font(.system(size: 28, weight: .medium)).accessibilityAddTraits(.isHeader)
      if let support, !support.isEmpty {
        Text(support).font(.system(size: 15)).foregroundColor(palette.variant).padding(.top, 6)
      }
    }
    .padding(.top, 28)
  }
}

private struct StatusTile: View {
  let kind: String
  let palette: SheetPalette
  @State private var turn = 0.0

  var body: some View {
    let background: Color = {
      switch kind {
      case "done": return palette.accent
      case "error": return palette.errorTile
      case "neutral": return palette.high
      default: return palette.strip
      }
    }()
    ZStack {
      RoundedRectangle(cornerRadius: 24).fill(background)
      switch kind {
      case "done": FeatherIcon(name: "check", size: 30, color: palette.onAccent)
      case "error": FeatherIcon(name: "alert", size: 30, color: palette.errorGlyph)
      case "neutral": FeatherIcon(name: "close", size: 30, color: palette.variant)
      default:
        Circle().trim(from: 0, to: 0.75)
          .stroke(palette.accent, style: StrokeStyle(lineWidth: 4, lineCap: .round))
          .frame(width: 30, height: 30)
          .rotationEffect(.degrees(turn - 90))
          .onAppear {
            withAnimation(.linear(duration: 1.2).repeatForever(autoreverses: false)) { turn = 360 }
          }
      }
    }
    .frame(width: 72, height: 72)
  }
}

private struct PrimaryButton: View {
  let title: String
  var symbol: String?
  let palette: SheetPalette
  let action: () -> Void

  var body: some View {
    Button(action: action) {
      HStack(spacing: 10) {
        if let symbol { FeatherIcon(name: symbol, size: 20, color: palette.onAccent) }
        Text(title).font(.system(size: 18, weight: .semibold))
      }
      .foregroundColor(palette.onAccent)
      .frame(maxWidth: .infinity)
      .frame(height: 64)
      .background(Capsule().fill(palette.accent))
    }
  }
}

private struct SecondaryButton: View {
  let title: String
  let palette: SheetPalette
  let action: () -> Void

  var body: some View {
    Button(action: action) {
      Text(title).font(.system(size: 16, weight: .medium)).foregroundColor(palette.accent)
        .frame(minHeight: 48).padding(.horizontal, 24)
    }
  }
}

// MARK: - tiles, flags, rows

private struct TileIcon: View {
  let tile: TileView
  let palette: SheetPalette
  let allowInsecure: Bool
  @State private var image: UIImage?

  var body: some View {
    let shape = RoundedRectangle(cornerRadius: 14)
    Group {
      if let image = image ?? IconStore.shared.cached(tile.iconUrl) {
        Image(uiImage: image).resizable().scaledToFill().frame(width: 44, height: 44).clipShape(shape)
      } else {
        ZStack {
          shape.fill(colorFrom(tile.background) ?? palette.high)
          let fg = colorFrom(tile.foreground) ?? palette.on
          if let glyph = tile.glyph {
            FeatherIcon(name: glyph, size: 22, color: fg)
          } else if let text = tile.text {
            Text(text)
              .font(.system(size: text.count > 3 ? 11 : (text.count > 1 ? 12 : 17), weight: text.count > 3 ? .bold : .heavy))
              .foregroundColor(fg)
          }
        }
      }
    }
    .frame(width: 44, height: 44)
    .task(id: tile.iconUrl) {
      if let url = tile.iconUrl, image == nil {
        image = await IconStore.shared.load(url, allowInsecure: allowInsecure)
      }
    }
  }
}

private struct FlagBands: View {
  let flag: FlagView

  var body: some View {
    let colors = flag.colors.map { colorFrom($0) ?? .gray }
    // `UInt8` on the wire: widened before it is summed.
    let weights = flag.weights.map { Int($0) }
    let total = Double(max(1, weights.reduce(0, +)))
    ZStack {
      GeometryReader { geo in
        switch flag.layout {
        case .diagonal:
          // Bands across the diagonal, as hard stops.
          let stops: [Gradient.Stop] = {
            var out: [Gradient.Stop] = []
            var at = 0.0
            for (i, w) in weights.enumerated() {
              out.append(.init(color: colors[i], location: at / total))
              at += Double(w)
              out.append(.init(color: colors[i], location: at / total))
            }
            return out
          }()
          Rectangle().fill(
            LinearGradient(stops: stops, startPoint: .topLeading, endPoint: .bottomTrailing))
        case .rows:
          VStack(spacing: 0) {
            ForEach(0..<colors.count, id: \.self) { i in
              colors[i].frame(height: geo.size.height * Double(weights[i]) / total)
            }
          }
        case .columns:
          HStack(spacing: 0) {
            ForEach(0..<colors.count, id: \.self) { i in
              colors[i].frame(width: geo.size.width * Double(weights[i]) / total)
            }
          }
        }
      }
      if flag.star {
        Text("★").font(.system(size: 9)).foregroundColor(Color(red: 0.99, green: 0.82, blue: 0.09))
      }
    }
    .frame(width: 28, height: 20)
    .clipShape(RoundedRectangle(cornerRadius: 4))
    .overlay(RoundedRectangle(cornerRadius: 4).stroke(Color.white.opacity(0.12), lineWidth: 1))
  }
}

/// One segment of a list: 24pt radii at the ends of the list, 6pt between.
private struct SegmentShape: Shape {
  let top: CGFloat
  let bottom: CGFloat

  func path(in rect: CGRect) -> Path {
    var p = Path()
    let t = min(top, rect.height / 2)
    let b = min(bottom, rect.height / 2)
    p.move(to: CGPoint(x: rect.minX + t, y: rect.minY))
    p.addLine(to: CGPoint(x: rect.maxX - t, y: rect.minY))
    p.addArc(center: CGPoint(x: rect.maxX - t, y: rect.minY + t), radius: t,
             startAngle: .degrees(-90), endAngle: .degrees(0), clockwise: false)
    p.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY - b))
    p.addArc(center: CGPoint(x: rect.maxX - b, y: rect.maxY - b), radius: b,
             startAngle: .degrees(0), endAngle: .degrees(90), clockwise: false)
    p.addLine(to: CGPoint(x: rect.minX + b, y: rect.maxY))
    p.addArc(center: CGPoint(x: rect.minX + b, y: rect.maxY - b), radius: b,
             startAngle: .degrees(90), endAngle: .degrees(180), clockwise: false)
    p.addLine(to: CGPoint(x: rect.minX, y: rect.minY + t))
    p.addArc(center: CGPoint(x: rect.minX + t, y: rect.minY + t), radius: t,
             startAngle: .degrees(180), endAngle: .degrees(270), clockwise: false)
    p.closeSubpath()
    return p
  }
}

/// The segments of a list: 2pt gaps, 24pt outer radii, 6pt inner.
private func segmentShape(_ index: Int, _ count: Int) -> SegmentShape {
  SegmentShape(top: index == 0 ? 24 : 6, bottom: index == count - 1 ? 24 : 6)
}

private struct RowListView: View {
  let rows: [ListRow]
  let palette: SheetPalette
  let actions: SheetActions
  let allowInsecure: Bool

  var body: some View {
    VStack(spacing: 2) {
      ForEach(0..<rows.count, id: \.self) { i in
        let row = rows[i]
        HStack(spacing: 16) {
          if let tile = row.tile { TileIcon(tile: tile, palette: palette, allowInsecure: allowInsecure) }
          VStack(alignment: .leading, spacing: 2) {
            Text(row.label).font(.system(size: 13)).foregroundColor(palette.variant)
            Text(row.value).font(.system(size: 16))
          }
          Spacer(minLength: 8)
          trailing(row.trailing)
        }
        .padding(.horizontal, 16).padding(.vertical, 12)
        .frame(minHeight: 72)
        .background(segmentShape(i, rows.count).fill(palette.container))
      }
    }
    .padding(.top, 20)
  }

  @ViewBuilder
  private func trailing(_ t: Trailing) -> some View {
    switch t {
    case .change(let change):
      Button(change.label) { actions.change(change.target) }
        .font(.system(size: 15, weight: .medium)).foregroundColor(palette.accent)
    case .switch(let toggle):
      Toggle("", isOn: Binding(get: { toggle.checked }, set: { actions.setRemember($0) }))
        .labelsHidden().tint(palette.accent).accessibilityHint(toggle.hint)
    case .none:
      EmptyView()
    }
  }
}

// MARK: - pages

private struct BusyPage: View {
  let text: String
  let chrome: Chrome?
  let palette: SheetPalette
  let actions: SheetActions

  var body: some View {
    PageFrame(
      chrome: chrome, back: false, palette: palette, onBack: actions.back, onClose: actions.cancel,
      closeLabel: chrome?.closeLabel ?? ""
    ) {
      VStack(spacing: 20) {
        ProgressView().scaleEffect(1.6).padding(.top, 80)
        Text(text).font(.system(size: 15)).multilineTextAlignment(.center)
      }
      .frame(maxWidth: .infinity)
    } bottom: {
      EmptyView()
    }
  }
}

private struct ChoosePage: View {
  let v: ScreenChooseMethodData
  let actions: SheetActions
  let palette: SheetPalette
  let allowInsecure: Bool

  var body: some View {
    let methods = v.methods
    PageFrame(
      chrome: v.chrome, back: false, palette: palette, onBack: actions.back, onClose: actions.cancel,
      closeLabel: v.chrome.closeLabel
    ) {
      Heading(title: v.title, palette: palette)
      VStack(spacing: 2) {
        ForEach(0..<methods.count, id: \.self) { i in
          let m = methods[i]
          Button {
            actions.selectMethod(m.code)
          } label: {
            HStack(spacing: 16) {
              TileIcon(tile: m.tile, palette: palette, allowInsecure: allowInsecure)
              VStack(alignment: .leading, spacing: 2) {
                Text(m.label).font(.system(size: 17, weight: .medium))
                if !m.subtitle.isEmpty {
                  Text(m.subtitle).font(.system(size: 14)).foregroundColor(palette.variant)
                }
              }
              Spacer(minLength: 8)
              FeatherIcon(name: "chevron", size: 18, color: palette.on)
            }
            .foregroundColor(palette.on)
            .padding(.horizontal, 16).padding(.vertical, 12)
            .frame(minHeight: 72)
            .background(segmentShape(i, methods.count).fill(palette.container))
          }
        }
      }
      .padding(.top, 20)
      ForEach(v.unsupported, id: \.text) {
        Text($0.text).font(.system(size: 14)).foregroundColor(palette.variant).padding(.top, 12)
      }
      if let none = v.noneText {
        Text(none).font(.system(size: 15)).foregroundColor(.red).padding(.top, 12)
      }
    } bottom: {
      EmptyView()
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

/// What the keyboard may type; the core reads the rest.
private func filtered(_ kind: String, _ text: String, _ max: Int) -> String {
  let kept: String
  switch kind {
  case "phone": kept = String(text.filter { $0.isNumber || " +-.()".contains($0) })
  case "card_number": kept = String(text.filter { $0.isNumber || $0 == " " || $0 == "-" })
  case "expiry", "cvc": kept = String(text.filter { $0.isNumber }.prefix(max))
  default: kept = text
  }
  return String(kept.prefix(64))
}

private extension InputView {
  /// The expiry's cells or the security code's.
  var isCells: Bool {
    if case .cells = self { return true }
    return false
  }

  /// The security code's cells never show what was typed.
  var isMaskedCells: Bool {
    if case .cells(let cells) = self { return cells.masked }
    return false
  }
}

private struct FieldPageView: View {
  let v: ScreenFieldData
  let actions: SheetActions
  let palette: SheetPalette
  @State private var text = ""
  @FocusState private var focused: Bool

  var body: some View {
    let f = v.field
    PageFrame(
      chrome: v.chrome, back: v.back, palette: palette, onBack: actions.back,
      onClose: actions.cancel, closeLabel: v.chrome.closeLabel
    ) {
      Heading(title: v.title, support: v.support, palette: palette)
      VStack(alignment: .leading, spacing: 8) {
        if f.input.isCells { cells(f) } else { box(f) }
        foot(f)
      }
      .padding(.top, 24)
    } bottom: {
      PrimaryButton(title: v.nextLabel, palette: palette, action: actions.next)
    }
    .onAppear {
      text = f.input.isMaskedCells ? "" : f.value
      focused = true
    }
    .onChange(of: f.value) { new in
      if !f.input.isCells, text != new { text = new }
    }
  }

  private func box(_ f: FieldView) -> some View {
    HStack(spacing: 12) {
      switch f.input {
      case .phone(let phone):
        countryButton(phone)
      case .card:
        FeatherIcon(name: "card", size: 22, color: palette.variant).padding(.leading, 8)
      default:
        Color.clear.frame(width: 8, height: 1)
      }
      ZStack(alignment: .leading) {
        if text.isEmpty && !f.hint.isEmpty {
          Text(f.hint).font(.system(size: 17)).foregroundColor(palette.variant)
        }
        TextField("", text: Binding(
          get: { text },
          set: { new in
            let cleaned = filtered(f.kind, new, Int(f.maxLen))
            text = cleaned
            actions.setField(cleaned)
          })
        )
        .keyboardType(keyboard(for: f.kind))
        .font(.system(size: 22, weight: .medium)).monospacedDigit()
        .focused($focused)
        .accessibilityLabel(f.label)
        .submitLabel(.next)
        .onSubmit { actions.next() }
      }
      if case .card(let card) = f.input, let mark = card.brand?.mark {
        Text(mark).font(.system(size: 15, weight: .heavy)).italic()
      }
    }
    .padding(.leading, 8).padding(.trailing, 16)
    .frame(height: 64)
    .background(RoundedRectangle(cornerRadius: 16).fill(palette.high))
    .overlay(RoundedRectangle(cornerRadius: 16).stroke(palette.accent, lineWidth: 2))
  }

  private func countryButton(_ input: InputViewPhoneData) -> some View {
    let label = HStack(spacing: 8) {
      FlagBands(flag: input.flag)
      Text(input.dial).font(.system(size: 17, weight: .medium))
      // One country on offer: nothing to open, so no arrow that promises it.
      if input.canChoose { FeatherIcon(name: "down", size: 16, color: palette.on) }
    }
    .padding(.leading, 10).padding(.trailing, input.canChoose ? 8 : 12)
    .frame(height: 48)
    .background(RoundedRectangle(cornerRadius: 12).fill(palette.highest))
    .foregroundColor(palette.on)
    return Group {
      if input.canChoose {
        Button(action: actions.openCountries) { label }.accessibilityLabel(input.buttonLabel)
      } else {
        label.accessibilityLabel(input.buttonLabel)
      }
    }
  }

  /// The expiry's two cells or the code's one masked cell per digit, over a hidden input.
  private func cells(_ f: FieldView) -> some View {
    var all: [CellView] = []
    var separator: String?
    if case .cells(let spec) = f.input {
      all = spec.cells
      separator = spec.separator
    }
    let cells = all
    let sep = separator
    let width: CGFloat = f.kind == "expiry" ? 72 : 56
    return ZStack(alignment: .leading) {
      TextField("", text: Binding(
        get: { text },
        set: { new in
          let cleaned = filtered(f.kind, new, Int(f.maxLen))
          text = cleaned
          actions.setField(cleaned)
        })
      )
      .keyboardType(.numberPad).focused($focused).opacity(0.01).frame(width: 1, height: 1)
      HStack(spacing: 8) {
        ForEach(0..<cells.count, id: \.self) { i in
          let cell = cells[i]
          if i > 0, let sep {
            Text(sep).font(.system(size: 24)).foregroundColor(palette.variant)
          }
          Text(cell.text).font(.system(size: 22, weight: .medium)).monospacedDigit()
            .frame(width: width, height: 56)
            .background(RoundedRectangle(cornerRadius: 14).fill(palette.high))
            .overlay(RoundedRectangle(cornerRadius: 14).stroke(cell.active ? palette.accent : .clear, lineWidth: 2))
        }
      }
      .contentShape(Rectangle())
      .onTapGesture { focused = true }
      .accessibilityLabel(f.label)
    }
  }

  @ViewBuilder
  private func foot(_ f: FieldView) -> some View {
    if let error = f.error {
      Text(error).font(.system(size: 13)).foregroundColor(.red)
    } else if let helper = f.helper {
      HStack(spacing: 6) {
        if helper.ok { FeatherIcon(name: "check", size: 14, color: palette.accent) }
        Text(helper.text).font(.system(size: 13)).foregroundColor(palette.variant)
      }
    }
  }
}

private struct CountryPageView: View {
  let v: ScreenCountryData
  let actions: SheetActions
  let palette: SheetPalette
  @State private var query = ""

  var body: some View {
    let countries = v.countries
    PageFrame(
      chrome: v.chrome, back: true, palette: palette, onBack: actions.back, onClose: actions.cancel,
      closeLabel: v.chrome.closeLabel
    ) {
      Heading(title: v.title, support: v.support, palette: palette)
      HStack(spacing: 12) {
        FeatherIcon(name: "search", size: 20, color: palette.variant)
        TextField(v.searchLabel, text: Binding(
          get: { query },
          set: { query = $0; actions.searchCountries($0) }))
          .font(.system(size: 17))
      }
      .padding(.horizontal, 16).frame(height: 64)
      .background(RoundedRectangle(cornerRadius: 16).fill(palette.high))
      .padding(.top, 20)
      VStack(spacing: 2) {
        ForEach(0..<countries.count, id: \.self) { i in
          let c = countries[i]
          Button { actions.pickCountry(c.region) } label: {
            HStack(spacing: 16) {
              ZStack {
                RoundedRectangle(cornerRadius: 14).fill(palette.high)
                FlagBands(flag: c.flag)
              }
              .frame(width: 44, height: 44)
              Text(c.name).font(.system(size: 17, weight: .medium))
              Spacer()
              Text(c.dial).font(.system(size: 15)).foregroundColor(palette.variant).monospacedDigit()
              if c.selected { FeatherIcon(name: "check", size: 20, color: palette.accent) }
            }
            .foregroundColor(palette.on)
            .padding(.horizontal, 16).padding(.vertical, 10)
            .frame(height: 64)
            .background(segmentShape(i, countries.count).fill(palette.container))
          }
        }
        if let none = v.noneText { Text(none).font(.system(size: 15)).foregroundColor(palette.variant) }
      }
      .padding(.top, 16)
    } bottom: {
      EmptyView()
    }
    .onAppear { query = v.query }
  }
}

private struct ReviewPageView: View {
  let v: ScreenReviewData
  let actions: SheetActions
  let palette: SheetPalette
  let allowInsecure: Bool

  var body: some View {
    PageFrame(
      chrome: v.chrome, back: v.back, palette: palette, onBack: actions.back,
      onClose: actions.cancel, closeLabel: v.chrome.closeLabel
    ) {
      Heading(title: v.title, palette: palette)
      RowListView(rows: v.rows, palette: palette, actions: actions, allowInsecure: allowInsecure)
      if let problem = v.problem {
        Text(problem).font(.system(size: 15)).foregroundColor(.red).padding(.top, 12)
      }
    } bottom: {
      PrimaryButton(title: v.payLabel, symbol: "lock", palette: palette, action: actions.pay)
    }
  }
}

private struct WaitingPage: View {
  let v: ScreenWaitingData
  let actions: SheetActions
  let palette: SheetPalette
  let allowInsecure: Bool

  var body: some View {
    PageFrame(
      chrome: v.chrome, back: false, palette: palette, onBack: actions.back, onClose: actions.cancel,
      closeLabel: v.chrome.closeLabel
    ) {
      Heading(title: v.title, support: v.support, status: "wait", palette: palette)
      RowListView(rows: v.rows, palette: palette, actions: actions, allowInsecure: allowInsecure)
    } bottom: {
      SecondaryButton(title: v.cancelLabel, palette: palette, action: actions.cancel)
    }
  }
}

private struct BankCheckPage: View {
  let v: ScreenBankCheckData
  let actions: SheetActions
  let palette: SheetPalette
  @StateObject private var page = BankPageController()

  var body: some View {
    // Back goes back in the bank's page first; the sheet's own cancel is the Close circle.
    PageFrame(
      chrome: v.chrome, back: page.canGoBack, palette: palette, onBack: { page.goBack() },
      onClose: actions.cancel, closeLabel: v.chrome.closeLabel
    ) {
      Heading(title: v.title, support: v.support, palette: palette)
      VStack(spacing: 0) {
        BankBar(v: v, palette: palette, onReload: { page.reload() })
        ZStack {
          if !page.loaded {
            VStack(spacing: 12) {
              ProgressView()
              Text(v.pageLabel).font(.system(size: 14)).foregroundColor(palette.variant)
            }
          }
          if let gate = VpayBankGate(
            challenge: v.challengeUrl, returnUrl: v.returnUrl, allowInsecure: v.allowInsecure)
          {
            BankWebView(gate: gate, controller: page)
          }
        }
        .frame(maxWidth: .infinity, minHeight: 320)
      }
      .background(RoundedRectangle(cornerRadius: 24).fill(palette.container))
      .clipShape(RoundedRectangle(cornerRadius: 24))
      .padding(.top, 20)
      Text(v.note)
        .font(.system(size: 13)).foregroundColor(palette.variant).multilineTextAlignment(.center)
        .frame(maxWidth: .infinity).padding(.top, 12)
    } bottom: {
      SecondaryButton(title: v.cancelLabel, palette: palette, action: actions.cancel)
    }
    .onAppear {
      page.onPage = actions.bankPage
      page.onReturned = actions.bankReturned
    }
  }
}

/// The bar over the page: a lock, the bank's host and path (from the core's view), and reload.
private struct BankBar: View {
  let v: ScreenBankCheckData
  let palette: SheetPalette
  let onReload: () -> Void

  var body: some View {
    let at = v.location
    HStack(spacing: 10) {
      FeatherIcon(
        name: at?.secure == false ? "alert" : "lock", size: 16,
        color: at?.secure == false ? palette.errorGlyph : palette.accent)
      (Text(at?.host ?? "").fontWeight(.medium).foregroundColor(palette.on)
        + Text(at.map { $0.path == "/" ? "" : $0.path } ?? "").foregroundColor(palette.variant))
        .font(.system(size: 14)).lineLimit(1).truncationMode(.tail)
        .frame(maxWidth: .infinity, alignment: .leading)
      Button(action: onReload) {
        FeatherIcon(name: "reload", size: 18, color: palette.on).frame(width: 36, height: 36)
      }
      .accessibilityLabel(v.reloadLabel)
    }
    .padding(.leading, 14).padding(.trailing, 4)
    .frame(height: 44)
    .background(RoundedRectangle(cornerRadius: 20).fill(palette.high))
    .padding(8)
  }
}

private struct DonePage: View {
  let v: ScreenDoneData
  let actions: SheetActions
  let palette: SheetPalette
  let allowInsecure: Bool

  /// The result's rows, and what the provider said, as one more row.
  private var allRows: [ListRow] {
    var rows = v.rows
    if let reason = v.providerReason {
      rows.append(
        ListRow(
          tile: TileView(glyph: "help", text: nil, background: nil, foreground: nil, iconUrl: nil),
          label: v.providerSaidLabel ?? "", value: reason, trailing: .none))
    }
    return rows
  }

  var body: some View {
    let status: String = {
      switch v.status {
      case "succeeded": return "done"
      case "canceled", "dismissed": return "neutral"
      default: return "error"
      }
    }()
    let rows = allRows
    return PageFrame(
      chrome: v.chrome, back: false, palette: palette, onBack: actions.back, onClose: actions.leave,
      closeLabel: v.chrome?.closeLabel ?? ""
    ) {
      Heading(title: v.title, support: v.body, status: status, palette: palette)
      if !rows.isEmpty {
        RowListView(rows: rows, palette: palette, actions: actions, allowInsecure: allowInsecure)
      }
      if let support = v.supportText {
        Text(support).font(.system(size: 14)).foregroundColor(palette.variant)
          .frame(maxWidth: .infinity).multilineTextAlignment(.center).padding(.top, 16)
      }
    } bottom: {
      PrimaryButton(
        title: v.primary.label, palette: palette,
        action: v.primary.action == "tryAgain" ? actions.tryAgain : actions.leave)
      if let s = v.secondary {
        SecondaryButton(
          title: s.label, palette: palette,
          action: s.action == "otherMethod" ? actions.otherMethod : actions.leave)
      }
    }
  }
}

private struct StopDialogView: View {
  let stop: StopDialog
  let actions: SheetActions
  let palette: SheetPalette

  var body: some View {
    ZStack {
      Color.black.opacity(0.6).ignoresSafeArea().onTapGesture { actions.keepWaiting() }
      VStack(alignment: .leading, spacing: 16) {
        Text(stop.title).font(.system(size: 24, weight: .medium)).accessibilityAddTraits(.isHeader)
        Text(stop.body).font(.system(size: 15)).foregroundColor(palette.variant)
        HStack(spacing: 8) {
          Spacer()
          Button(action: actions.stopWaiting) {
            Text(stop.stopLabel).font(.system(size: 15, weight: .medium)).foregroundColor(palette.accent)
              .frame(minHeight: 48).padding(.horizontal, 16)
          }
          Button(action: actions.keepWaiting) {
            Text(stop.keepLabel).font(.system(size: 15, weight: .semibold)).foregroundColor(palette.onAccent)
              .frame(minHeight: 48).padding(.horizontal, 24)
              .background(Capsule().fill(palette.accent))
          }
        }
        .padding(.top, 8)
      }
      .padding(24)
      .background(RoundedRectangle(cornerRadius: 28).fill(palette.high))
      .padding(.horizontal, 24)
    }
  }
}
