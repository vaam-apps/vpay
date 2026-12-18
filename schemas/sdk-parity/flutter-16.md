# The Flutter checkout plugin — `sdks/flutter/vpay_checkout_flutter` (16/18)

| Capability | `sdks/flutter/vpay_checkout_flutter` |
| --- | --- |
| `select_rail` is reached only for more than one supported rail, and skipped straight to the single rail's entry screen otherwise | ✅ `select_rail lists an unsupported rail with its own code (D9) alongside the supported one`, `renders the loading screen, then the msisdn form for one supported rail` |
| D9: a rail this sheet cannot drive is listed with its own code, never silently dropped; the only rail offered being unsupported refuses outright | ✅ `select_rail lists an unsupported rail with its own code (D9) alongside the supported one`, `a session offering only an unsupported rail refuses outright (D9)` |
| i18n: 2 locales, ~71 keys, French default — a caller that names no locale gets French | ✅ `both dictionaries carry the same keys, with one stated divergence`, `French default: VpayLocale.fallback is fr`, `French is the default locale — no locale argument given` |
| A rail's `label_key` resolves through the catalogue; an unknown rail falls back to the deployment's own configured name and then its raw code | ✅ `resolves a known rail through the catalogue`, `an unknown rail's label_key falls back to the deployment's own display_name`, `an unknown rail with no configured name falls back to its raw code` |
| `providerReason` is rendered beside, never instead of, the translated failure line | ✅ `a failed outcome shows the rail's own providerReason beside the translated failure line, never instead of it` |
