# TypeScript conventions

- TS strict, plus `noUncheckedIndexedAccess` and `exactOptionalPropertyTypes`.
- Both apps compose the published `@vaam-apps/ui` (daisyUI 5 on Tailwind 4; behaviour from Headless UI and Radix). Its themes register as `dark` (the default) and an opt-in `light`, not `bumblebee`. `frontends/apps/checkout` adds a runtime brand-colour retarget (`src/config/theme.ts`); the dashboard does not. `cargo xtask verify-ui` gates the daisyUI half. Do not hand-roll a component the library already solves.
- Status colour and copy come from `@vpay/tokens`. A status must not be green in one view and grey in another. `verify-ui` check 7a-ii refuses `@vaam-apps/ui`'s `text-state-<hue>-fg`, `bg-state-<hue>-bg`, `border-state-<hue>-border` and `text-destructive` tokens written directly in an app; use `defineStatusSystem` (`StatusPill`/`StateChip`) or an `InlineBanner` variant.
- The dashboard never holds a merchant API key. It calls `/dash/v1` server-side. ([ADR-0008](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0008-dashboard-scope.md))

Back to the [rules](../engineering-rules.md).
