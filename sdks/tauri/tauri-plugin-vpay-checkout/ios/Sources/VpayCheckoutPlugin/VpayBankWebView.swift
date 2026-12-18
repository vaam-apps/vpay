import SwiftUI
import WebKit

/// What the bank's page tells the sheet, and what the sheet tells the page.
final class BankPageController: ObservableObject {
  fileprivate weak var web: WKWebView?
  /// Back may go back in the page.
  @Published var canGoBack = false
  /// The page finished loading: the slot's spinner can go.
  @Published var loaded = false
  var onPage: (String) -> Void = { _ in }
  var onReturned: () -> Void = {}

  func reload() { web?.reload() }
  func goBack() { web?.goBack() }
}

/// The bank's page: a web view that can only go where `gate` says, with a data
/// store that is never written to disk. Nothing of the host app is in it (no
/// script message handler).
///
/// What it turns off: new windows, downloads, camera and microphone, and the
/// phone-number and address detectors. JavaScript stays on: banks' pages do not
/// work without it.
struct BankWebView: UIViewRepresentable {
  let gate: VpayBankGate
  @ObservedObject var controller: BankPageController

  func makeCoordinator() -> Coordinator { Coordinator(gate: gate, controller: controller) }

  func makeUIView(context: Context) -> WKWebView {
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    config.preferences.javaScriptCanOpenWindowsAutomatically = false
    config.dataDetectorTypes = []
    config.mediaTypesRequiringUserActionForPlayback = .all
    let web = WKWebView(frame: .zero, configuration: config)
    web.navigationDelegate = context.coordinator
    web.uiDelegate = context.coordinator
    web.isOpaque = false
    web.backgroundColor = .clear
    controller.web = web
    if let url = URL(string: gate.challengeUrl) { web.load(URLRequest(url: url)) }
    return web
  }

  func updateUIView(_ web: WKWebView, context: Context) {}

  final class Coordinator: NSObject, WKNavigationDelegate, WKUIDelegate {
    let gate: VpayBankGate
    let controller: BankPageController

    init(gate: VpayBankGate, controller: BankPageController) {
      self.gate = gate
      self.controller = controller
    }

    func webView(
      _ webView: WKWebView, decidePolicyFor navigationAction: WKNavigationAction,
      decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
    ) {
      // No target frame is a new window: refused.
      guard let url = navigationAction.request.url?.absoluteString,
        let target = navigationAction.targetFrame
      else {
        decisionHandler(.cancel)
        return
      }
      // WebKit does not say a navigation is a server redirect; `.other` is what a
      // redirect hop arrives as (a script's own navigation does too).
      let verdict = gate.decide(
        url, frame: target.isMainFrame ? .main : .sub,
        redirect: navigationAction.navigationType == .other)
      switch verdict {
      case .allow:
        decisionHandler(.allow)
      case .done:
        decisionHandler(.cancel)
        webView.stopLoading()
        DispatchQueue.main.async { self.controller.onReturned() }
      case .refuse:
        decisionHandler(.cancel)
      }
    }

    // A response the web view cannot show is a download: refused.
    func webView(
      _ webView: WKWebView, decidePolicyFor navigationResponse: WKNavigationResponse,
      decisionHandler: @escaping (WKNavigationResponsePolicy) -> Void
    ) {
      decisionHandler(navigationResponse.canShowMIMEType ? .allow : .cancel)
    }

    func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
      if let url = webView.url?.absoluteString { controller.onPage(url) }
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
      controller.loaded = true
      controller.canGoBack = webView.canGoBack
    }

    func webView(
      _ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration,
      for navigationAction: WKNavigationAction, windowFeatures: WKWindowFeatures
    ) -> WKWebView? { nil }

    func webView(
      _ webView: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin,
      initiatedByFrame frame: WKFrameInfo, type: WKMediaCaptureType,
      decisionHandler: @escaping (WKPermissionDecision) -> Void
    ) {
      decisionHandler(.deny)
    }
  }
}
