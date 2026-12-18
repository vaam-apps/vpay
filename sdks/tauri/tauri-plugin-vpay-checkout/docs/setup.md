# Tauri setup

1. Add the crate to `src-tauri/Cargo.toml`. Not by version: the crate is `publish = false`, so
   `tauri-plugin-vpay-checkout = "0.4"` never resolves. Depend on the repository, and pin `tag` or `rev` for anything you
   ship, not `branch`:

   ```toml
   [dependencies]
   tauri-plugin-vpay-checkout = { git = "https://github.com/vaam-apps/vpay", tag = "vX.Y.Z" }
   ```

   Cargo finds the crate by its `name`, so no subdirectory key is needed. An in-repository consumer uses
   `{ path = "../../../sdks/tauri/tauri-plugin-vpay-checkout" }`, as `examples/tauri-checkout` does.

2. Register it in `src-tauri/src/lib.rs`:

   ```rust
   tauri::Builder::default().plugin(tauri_plugin_vpay_checkout::init())
   ```

3. Grant the permission in `src-tauri/capabilities/default.json`:

   ```json
   { "permissions": ["vpay-checkout:default"] }
   ```

Without step 3 Tauri denies the two commands and `start` answers `unresolved` with `platform_window_failed`. That is
correct, and confusing if the capability is what is missing.

The Swift sheet needs iOS 15. Set `bundle > iOS > minimumSystemVersion` to `"15.0"` or newer; Tauri's default, 14.0,
stops the build.

Back to the [plugin](../README.md).
