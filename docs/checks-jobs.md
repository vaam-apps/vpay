# The jobs, by group

- **Build and test:** `build`, `build-rust`, `build-web`, `build-dist`, `test`, `test-rust`, `test-rust-all`, `test-doc`, `test-web`, `verify-ignored`.
- **Format and lint:** `fmt`, `fmt-check`, `clippy`, `lint`, `lint-web`, `deny`, `audit-web`.
- **SDKs and web:** `test-sdk-*`, `build-sdk-*`, `build-checkout-browser`, `build-storybook`, `test-storybook`, `wasm-tools`, `build-wasm`, `dashboards`, `dashboards-check`.
- **Schema and generated files:** `check-schema`, `gen-dash-client`, `gen-pigeon`, `verify-generated`, `cratestack-version`, `migrations-manifest`.
- **Tauri plugin:** `test-tauri-*`, `clippy-tauri-rust`, `check-tauri-mobile`, `gen-tauri-wire-types`, `compile-tauri-android`, `compile-tauri-ios`.
- **Flutter plugin:** `install-flutter`, `analyze-flutter`, `test-flutter`, `test-flutter-web`, `test-flutter-e2e`, `test-flutter-emulator`.
- **Chart and release:** `helm-check`, `test-alert-rules`, `release-dry-run`.
- **Demo stack:** `gen-demo-keys`, `demo`, `demo-up`, `demo-walk`, `demo-status`, `demo-down`, `demo-staff`, `e2e-specs`, `test-e2e`, `stripe-compat`, `sdk-live`.
- **Manual tools:** `mtn-sandbox <setup|pay|status|reset>`.

The demo stack's ports come from `VPAY_DEMO_*`: `VPAY_DEMO_PORT=18084 cargo xtask demo` moves the server.

Some jobs call a tool you install yourself: `docker`, `helm`, `kubeconform`, `promtool`, `pnpm`, `cratestack` (version in
`schemas/cratestack.version`), `flutter`, `adb`, `openssl`, `curl`. A job that needs a missing tool stops first and names it.

Back to the [checks](checks.md).
