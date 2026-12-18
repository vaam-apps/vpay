# Rail icons

Each rail a checkout session lists carries an `icon_url`: an absolute URL of a PNG the payer's native sheet draws beside
the method's name.

By default it is one of vpay's own icons (not any operator's logo), served without a credential from
`GET /v1/browser/rail-icons/{mtn|orange|card|generic}.png` under `deployment.public_base_url`, cacheable for a day.

An operator replaces one in the config overlay:

```yaml
checkout:
  rail_icons:
    <rail code or method type>: <https URL>
```

vpay hands that URL on and does not fetch it.

Back to [`/v1/browser`](browser.md).
