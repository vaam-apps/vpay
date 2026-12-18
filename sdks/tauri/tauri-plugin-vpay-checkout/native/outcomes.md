# Outcomes, icons, theme and hosts

## How it ends

`NativeOutcome`:

- `dismissed`, `stage: "beforePay"` (`confirmSent: false`): closed before Pay, nothing sent. Cancel the order.
- `dismissed`, `stage: "waiting"` (`confirmSent: true`): stopped waiting after Pay; the request may still be approved. Show pending and fulfil from the webhook.
- `succeeded`, `failed`, `canceled`, `timedOut`, `useInApp`, `unavailable`.

A `failed` outcome comes when the payer leaves the Not paid page: Try again keeps the sheet open.

## Icons and theme

Each rail of the session carries an `icon_url`, a PNG on the API's public origin (or the operator's, via
`checkout.rail_icons`). Nothing is bundled. The loader is in-memory, https only (`allowInsecure` opens `http` for demo
stacks). Until one loads, the core's tile is drawn: brand colours and name for MTN Mobile Money and Orange Money (rail
code `mtn_momo`/`mtn_wallet`, `orange_money`/`orange_wallet`), the initial for others.

The seed colour is the app's `theme.primary` (`#RRGGBB`), else the deployment's `branding.primary_color`, else a default.
`theme.dark` forces dark or light; else the system decides. From Rust set `NativeCheckout::theme` (`SheetTheme { primary, dark }`).

See also [the network loop and hosts](hosts.md). Back to [the sheet](../NATIVE.md).
