# Configuration traps

- **`src-tauri/tauri.conf.json`'s `version` is `0.0.1`, not `0.0.0`.** The Android build refuses `0.0.0`: "must be at least `0.0.1`". Everything else here is `0.0.0`, a private example never released.
- **`app.security.csp` allows `connect-src` to `https:` and `http:`.** The page fetches whatever base URL the payer typed, and the demo stack is plain HTTP. Everything else is `'self'`, with no `'unsafe-eval'`. A real app should narrow `connect-src` to its own API origin.

## `src-tauri/gen/` is not tracked

`tauri android init` and `tauri ios init` write a full Gradle and Xcode project under `src-tauri/gen/`, with absolute paths
to this machine and build output, all reproduced by re-running `init`. The whole tree is gitignored, and the commands in
[run it](run.md) bring it back.

Back to the [example](../README.md).
