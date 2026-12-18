# 0040: the deployment document and presentation

Detail of decisions 2 and 3 of [ADR 0040](0040-tauri-checkout-confirms-mobile-money-natively.md).

- The document carries branding (display name, logo, primary colour, support contact), `allowed_methods` (an operator floor the caller can narrow, never widen), `features.page_memory`, and the new `presentation` block.
- `presentation` is set from the checkout's `config.yaml`, so from Helm values.
- `in_app` keeps the Custom Tab and `SFSafariViewController` paths for deployments that want them.
- The calling app cannot override the deployment.
