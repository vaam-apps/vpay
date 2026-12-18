# Customising the sheet

Every colour is a `ColorScheme` role, never a hardcoded `Color`. Pass a `VpayCheckoutTheme`
(`lib/src/sheet/checkout_theme.dart`) to `showVpayCheckoutSheet`, `showVpayCheckoutSheetRoute` or `VpayCheckoutSheet`:

```dart
await showVpayCheckoutSheet(
  context,
  sessionUrl: sessionUrl,
  baseUrl: 'https://api.vpay.example',
  publishableKey: 'pk_test_…',
  theme: const VpayCheckoutTheme(seedColor: Colors.teal),
);
```

Colour precedence, highest first:

1. `theme.colorScheme`, verbatim.
2. `theme.seedColor`, via `ColorScheme.fromSeed`.
3. The deployment's `primary_color` from `/.well-known/vpay-checkout` (fetched by `prepareCheckout`), unless `theme.useDeploymentBrandColor: false`.
4. The host app's `ThemeData`.

`VpayCheckoutTheme` also carries corner radii, minimum tap target, padding, filled or outlined fields and a `TextTheme`
override. Other parameters: `merchantName` (named in the summary), `locale` (`VpayLocale.fr` default, or `.en`),
`allowedMethods` (can only narrow what the server allows), `borderRadius` (`showVpayCheckoutSheet` only; beats
`theme.sheetCornerRadius`).

Material 3 is the default (Flutter 3.16 and later; this package needs `>=3.47.0`).

See [what you cannot customise](limits.md). Back to the [package](../README.md).
