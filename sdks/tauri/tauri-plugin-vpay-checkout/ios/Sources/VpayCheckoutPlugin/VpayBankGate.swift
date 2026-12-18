import Foundation

/// What a navigation is: the page itself, or a frame inside it.
enum BankFrame { case main, sub }

/// The answer to one navigation.
enum BankVerdict { case allow, done, refuse }

/// Which navigations the bank's page may make. The rules are the Rust core's
/// (`core/src/bank.rs`); a web view asks synchronously, in the middle of a
/// navigation, so the core's event channel cannot answer and these few rules are
/// written again here, as in `BankGate.kt`. The core's table of cases
/// (`core/tests/bank_gate.json`) is what both copies must answer the same.
///
///  - the bank's origin, and each origin a redirect leads to, load;
///  - the return URL (same origin and path, any query) ends the page;
///  - anything else is refused: it never opens, and never reaches the system browser.
final class VpayBankGate {
  private struct Parsed {
    let scheme: String
    let host: String?
    let port: Int
    let path: String
    let hasCredentials: Bool
    var origin: String { "\(scheme)://\(host ?? ""):\(port)" }

    init?(_ url: String) {
      guard let parts = URLComponents(string: url), let scheme = parts.scheme?.lowercased() else {
        return nil
      }
      self.scheme = scheme
      self.host = parts.host?.lowercased()
      self.port = parts.port ?? (scheme == "https" ? 443 : scheme == "http" ? 80 : -1)
      let path = parts.percentEncodedPath
      self.path = path.isEmpty ? "/" : path
      self.hasCredentials = parts.user != nil || parts.password != nil
    }
  }

  let challengeUrl: String
  private let scheme: String
  private let returnOrigin: String
  private let returnPath: String
  /// Origins the page may navigate to: the challenge's, then each one a redirect led to.
  private var origins: [String]
  private let lock = NSLock()

  /// Nil when either URL cannot be trusted; the core checks the same, so this does not happen.
  init?(challenge: String, returnUrl: String, allowInsecure: Bool) {
    guard let c = Parsed(challenge), let r = Parsed(returnUrl) else { return nil }
    let schemeOk = c.scheme == "https" || (allowInsecure && c.scheme == "http")
    guard schemeOk, c.host != nil, !c.hasCredentials else { return nil }
    guard r.scheme == "http" || r.scheme == "https", r.host != nil, !r.hasCredentials else {
      return nil
    }
    self.challengeUrl = challenge
    self.scheme = c.scheme
    self.returnOrigin = r.origin
    self.returnPath = r.path
    self.origins = [c.origin]
  }

  /// `redirect` is true when the server sent the payer there (a 3xx), false for a tap, a script or a form.
  func decide(_ url: String, frame: BankFrame, redirect: Bool) -> BankVerdict {
    lock.lock()
    defer { lock.unlock() }
    guard let at = Parsed(url) else { return .refuse }
    if frame == .sub && url == "about:blank" { return .allow }
    let isReturn = at.origin == returnOrigin && at.path == returnPath
    // The challenge's scheme: a page given `https` never falls to `http`, and
    // `javascript:`, `data:`, `file:` and the rest never load.
    if at.scheme != scheme && !(frame == .main && isReturn) { return .refuse }
    if at.host == nil || at.hasCredentials { return .refuse }
    if frame == .main && isReturn { return .done }
    if origins.contains(at.origin) { return .allow }
    switch frame {
    // A frame is the bank's own device check or logo: it cannot take the payer anywhere.
    case .sub: return .allow
    case .main:
      if redirect {
        origins.append(at.origin)
        return .allow
      }
      return .refuse
    }
  }

  func reachesReturn(_ url: String) -> Bool {
    guard let at = Parsed(url) else { return false }
    return at.origin == returnOrigin && at.path == returnPath
  }
}
