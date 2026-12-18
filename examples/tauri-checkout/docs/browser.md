# A plain browser (no Tauri)

```bash
pnpm --filter @vpay/example-tauri-checkout dev     # http://localhost:1420
```

`defaultHost()` sees it is not inside Tauri and returns the web host: a `window.open` popup listening for the pinned
`vpay:complete` message. `stopUrls` and the insecure opt-in do not apply.

Back to the [example](../README.md).
