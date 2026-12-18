import SwiftUI

/// The sheet's icons, and the only icons it draws: Feather (feathericons.com,
/// `feather-icons` 4.29.2, MIT). A 24 unit grid, a 2 unit stroke, round caps and
/// joins, no fill. Each icon is one `Path` written out below, once, by hand from
/// Feather's shapes (arcs as cubic curves, so no SVG parser is needed); nothing is
/// generated at build time and no SF Symbol is used (`verify-icons` fails on
/// `systemName:`). A new icon is a new `case`, copied from Feather.
///
/// The names are the ones the core may send as a tile's `glyph`, plus the
/// sheet's own chrome icons; each comment names the Feather icon it draws.
struct FeatherShape: Shape {
  let name: String

  func path(in rect: CGRect) -> Path {
    let s = min(rect.width, rect.height) / 24
    let ox = rect.minX + (rect.width - 24 * s) / 2
    let oy = rect.minY + (rect.height - 24 * s) / 2
    func pt(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: ox + x * s, y: oy + y * s) }
    var p = Path()
    switch name {
  case "back":  // arrow-left
    p.move(to: pt(19, 12))
    p.addLine(to: pt(5, 12))
    p.move(to: pt(12, 19))
    p.addLine(to: pt(5, 12))
    p.addLine(to: pt(12, 5))
  case "close":  // x
    p.move(to: pt(18, 6))
    p.addLine(to: pt(6, 18))
    p.move(to: pt(6, 6))
    p.addLine(to: pt(18, 18))
  case "chevron":  // chevron-right
    p.move(to: pt(9, 18))
    p.addLine(to: pt(15, 12))
    p.addLine(to: pt(9, 6))
  case "card":  // credit-card
    p.move(to: pt(3, 4))
    p.addLine(to: pt(21, 4))
    p.addCurve(to: pt(23, 6), control1: pt(22.105, 4), control2: pt(23, 4.895))
    p.addLine(to: pt(23, 18))
    p.addCurve(to: pt(21, 20), control1: pt(23, 19.105), control2: pt(22.105, 20))
    p.addLine(to: pt(3, 20))
    p.addCurve(to: pt(1, 18), control1: pt(1.895, 20), control2: pt(1, 19.105))
    p.addLine(to: pt(1, 6))
    p.addCurve(to: pt(3, 4), control1: pt(1, 4.895), control2: pt(1.895, 4))
    p.closeSubpath()
    p.move(to: pt(1, 10))
    p.addLine(to: pt(23, 10))
  case "phone":  // smartphone
    p.move(to: pt(7, 2))
    p.addLine(to: pt(17, 2))
    p.addCurve(to: pt(19, 4), control1: pt(18.105, 2), control2: pt(19, 2.895))
    p.addLine(to: pt(19, 20))
    p.addCurve(to: pt(17, 22), control1: pt(19, 21.105), control2: pt(18.105, 22))
    p.addLine(to: pt(7, 22))
    p.addCurve(to: pt(5, 20), control1: pt(5.895, 22), control2: pt(5, 21.105))
    p.addLine(to: pt(5, 4))
    p.addCurve(to: pt(7, 2), control1: pt(5, 2.895), control2: pt(5.895, 2))
    p.closeSubpath()
    p.move(to: pt(12, 18))
    p.addLine(to: pt(12.01, 18))
  case "calendar":  // calendar
    p.move(to: pt(5, 4))
    p.addLine(to: pt(19, 4))
    p.addCurve(to: pt(21, 6), control1: pt(20.105, 4), control2: pt(21, 4.895))
    p.addLine(to: pt(21, 20))
    p.addCurve(to: pt(19, 22), control1: pt(21, 21.105), control2: pt(20.105, 22))
    p.addLine(to: pt(5, 22))
    p.addCurve(to: pt(3, 20), control1: pt(3.895, 22), control2: pt(3, 21.105))
    p.addLine(to: pt(3, 6))
    p.addCurve(to: pt(5, 4), control1: pt(3, 4.895), control2: pt(3.895, 4))
    p.closeSubpath()
    p.move(to: pt(16, 2))
    p.addLine(to: pt(16, 6))
    p.move(to: pt(8, 2))
    p.addLine(to: pt(8, 6))
    p.move(to: pt(3, 10))
    p.addLine(to: pt(21, 10))
  case "clock":  // clock
    p.move(to: pt(2, 12))
    p.addCurve(to: pt(12, 22), control1: pt(2, 17.523), control2: pt(6.477, 22))
    p.addCurve(to: pt(22, 12), control1: pt(17.523, 22), control2: pt(22, 17.523))
    p.addCurve(to: pt(12, 2), control1: pt(22, 6.477), control2: pt(17.523, 2))
    p.addCurve(to: pt(2, 12), control1: pt(6.477, 2), control2: pt(2, 6.477))
    p.closeSubpath()
    p.move(to: pt(12, 6))
    p.addLine(to: pt(12, 12))
    p.addLine(to: pt(16, 14))
  case "help":  // help-circle
    p.move(to: pt(2, 12))
    p.addCurve(to: pt(12, 22), control1: pt(2, 17.523), control2: pt(6.477, 22))
    p.addCurve(to: pt(22, 12), control1: pt(17.523, 22), control2: pt(22, 17.523))
    p.addCurve(to: pt(12, 2), control1: pt(22, 6.477), control2: pt(17.523, 2))
    p.addCurve(to: pt(2, 12), control1: pt(6.477, 2), control2: pt(2, 6.477))
    p.closeSubpath()
    p.move(to: pt(9.09, 9))
    p.addCurve(to: pt(12.427, 7.039), control1: pt(9.575, 7.62), control2: pt(10.985, 6.791))
    p.addCurve(to: pt(14.92, 10), control1: pt(13.869, 7.286), control2: pt(14.922, 8.537))
    p.addCurve(to: pt(11.92, 13), control1: pt(14.92, 12), control2: pt(11.92, 13))
    p.move(to: pt(12, 17))
    p.addLine(to: pt(12.01, 17))
  case "receipt":  // file-text
    p.move(to: pt(14, 2))
    p.addLine(to: pt(6, 2))
    p.addCurve(to: pt(4, 4), control1: pt(4.895, 2), control2: pt(4, 2.895))
    p.addLine(to: pt(4, 20))
    p.addCurve(to: pt(6, 22), control1: pt(4, 21.105), control2: pt(4.895, 22))
    p.addLine(to: pt(18, 22))
    p.addCurve(to: pt(20, 20), control1: pt(19.105, 22), control2: pt(20, 21.105))
    p.addLine(to: pt(20, 8))
    p.closeSubpath()
    p.move(to: pt(14, 2))
    p.addLine(to: pt(14, 8))
    p.addLine(to: pt(20, 8))
    p.move(to: pt(16, 13))
    p.addLine(to: pt(8, 13))
    p.move(to: pt(16, 17))
    p.addLine(to: pt(8, 17))
    p.move(to: pt(10, 9))
    p.addLine(to: pt(9, 9))
    p.addLine(to: pt(8, 9))
  case "lock":  // lock
    p.move(to: pt(5, 11))
    p.addLine(to: pt(19, 11))
    p.addCurve(to: pt(21, 13), control1: pt(20.105, 11), control2: pt(21, 11.895))
    p.addLine(to: pt(21, 20))
    p.addCurve(to: pt(19, 22), control1: pt(21, 21.105), control2: pt(20.105, 22))
    p.addLine(to: pt(5, 22))
    p.addCurve(to: pt(3, 20), control1: pt(3.895, 22), control2: pt(3, 21.105))
    p.addLine(to: pt(3, 13))
    p.addCurve(to: pt(5, 11), control1: pt(3, 11.895), control2: pt(3.895, 11))
    p.closeSubpath()
    p.move(to: pt(7, 11))
    p.addLine(to: pt(7, 7))
    p.addCurve(to: pt(12, 2), control1: pt(7, 4.239), control2: pt(9.239, 2))
    p.addCurve(to: pt(17, 7), control1: pt(14.761, 2), control2: pt(17, 4.239))
    p.addLine(to: pt(17, 11))
  case "check":  // check
    p.move(to: pt(20, 6))
    p.addLine(to: pt(9, 17))
    p.addLine(to: pt(4, 12))
  case "bookmark":  // bookmark
    p.move(to: pt(19, 21))
    p.addLine(to: pt(12, 16))
    p.addLine(to: pt(5, 21))
    p.addLine(to: pt(5, 5))
    p.addCurve(to: pt(7, 3), control1: pt(5, 3.895), control2: pt(5.895, 3))
    p.addLine(to: pt(17, 3))
    p.addCurve(to: pt(19, 5), control1: pt(18.105, 3), control2: pt(19, 3.895))
    p.closeSubpath()
  case "search":  // search
    p.move(to: pt(3, 11))
    p.addCurve(to: pt(11, 19), control1: pt(3, 15.418), control2: pt(6.582, 19))
    p.addCurve(to: pt(19, 11), control1: pt(15.418, 19), control2: pt(19, 15.418))
    p.addCurve(to: pt(11, 3), control1: pt(19, 6.582), control2: pt(15.418, 3))
    p.addCurve(to: pt(3, 11), control1: pt(6.582, 3), control2: pt(3, 6.582))
    p.closeSubpath()
    p.move(to: pt(21, 21))
    p.addLine(to: pt(16.65, 16.65))
  case "down":  // chevron-down
    p.move(to: pt(6, 9))
    p.addLine(to: pt(12, 15))
    p.addLine(to: pt(18, 9))
  case "reload":  // rotate-cw
    p.move(to: pt(23, 4))
    p.addLine(to: pt(23, 10))
    p.addLine(to: pt(17, 10))
    // The arc of radius 9 around (12, 12), from 19 degrees to 315, as short lines.
    var degrees = 19.4
    while degrees <= 315 {
      let r = degrees * .pi / 180
      let point = pt(12 + 9 * CGFloat(cos(r)), 12 + 9 * CGFloat(sin(r)))
      if degrees == 19.4 { p.move(to: point) } else { p.addLine(to: point) }
      degrees += 10
    }
    p.addLine(to: pt(18.37, 5.64))
    p.addLine(to: pt(23, 10))
  case "alert":  // alert-circle
    p.move(to: pt(2, 12))
    p.addCurve(to: pt(12, 22), control1: pt(2, 17.523), control2: pt(6.477, 22))
    p.addCurve(to: pt(22, 12), control1: pt(17.523, 22), control2: pt(22, 17.523))
    p.addCurve(to: pt(12, 2), control1: pt(22, 6.477), control2: pt(17.523, 2))
    p.addCurve(to: pt(2, 12), control1: pt(6.477, 2), control2: pt(2, 6.477))
    p.closeSubpath()
    p.move(to: pt(12, 8))
    p.addLine(to: pt(12, 12))
    p.move(to: pt(12, 16))
    p.addLine(to: pt(12.01, 16))
  default: break
    }
    return p
  }
}

/// A Feather icon at `size`, stroked 2 units of the 24 unit grid in `color`.
struct FeatherIcon: View {
  let name: String
  var size: CGFloat = 24
  var color: Color = .primary

  var body: some View {
    FeatherShape(name: name)
      .stroke(color, style: StrokeStyle(lineWidth: 2 * size / 24, lineCap: .round, lineJoin: .round))
      .frame(width: size, height: size)
      .accessibilityHidden(true)
  }
}
