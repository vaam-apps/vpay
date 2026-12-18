# The Tauri checkout plugin — `sdks/tauri/tauri-plugin-vpay-checkout` (4/19)

| Capability | `sdks/tauri/tauri-plugin-vpay-checkout` |
| --- | --- |
| The window's one event cannot be lost, whenever the host reports it, and a second one changes nothing | ✅ `an outcome reported from inside show(), before it resolves, is still received`, `an outcome reported after show() resolves is still received`, `a host that reports twice drives exactly one poll and answers once`, `resolves unresolved with a fixed message that never quotes the thrown value` |
| D6's insecure-base opt-in reaches the host instead of being hard-coded or re-derived from the scheme | ✅ `allowInsecureUrl mirrors allowInsecureBaseUrl instead of being hard-coded false`, `and stays false for an https base, which is every non-demo deployment` |
