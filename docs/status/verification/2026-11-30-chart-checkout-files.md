# The chart supplies the checkout page's two files

_Written 2026-11-30 on a branch from `master` (`a24ab86e`). The status row is in
[infrastructure.md](../infrastructure.md); this page is what was run, and what was not._

## What was missing

The checkout page reads `branding.yaml` and `config.yaml` once, at start
([runtime-configuration.md](../../flows/hosted-checkout/runtime-configuration.md)).
`deploy/helm/vpay` rendered no ConfigMap for them and the checkout Deployment
has a read-only root filesystem with no other volume, so a Kubernetes
deployment had no way to set the page's name, logo, colour, support line or
allowed methods. Issue #73 decided to template both from values and was closed
on 2026-09-11; chart 0.20.0 and `master` at `a24ab86e` still had neither.

## What changed

- `values.yaml`: `checkout.branding: {}` and `checkout.config: {}`.
- `values.schema.json`: both typed with the keys `frontends/apps/checkout/src/config/settings.ts`
  reads, `additionalProperties: false`; `primary_color` must be `#rrggbb`,
  `logo_url` and `public_base_url` http(s), `allowed_methods` at least one
  `[a-z0-9_]+` code.
- `templates/_helpers.tpl`: `vpay.checkoutFiles`, the ConfigMap `data`
  entries; `config.yaml` is wrapped in the `checkout:` key the page reads.
- `templates/configmap-checkout.yaml` (new): `<release>-checkout`, rendered only
  when the page is enabled and at least one value is set.
- `templates/deployment-checkout.yaml`: the volume and its mount at
  `/etc/vpay/checkout` (the page's default paths), and a
  `checksum/checkout-files` pod annotation.
- `ci/values-full.yaml` sets both; the `justfile`'s `helm-check` asserts the
  ConfigMap, both files, the mount and the checksum.
- Docs: the chart README, dated corrections in `docs/flows/configuration.md`
  and `docs/flows/hosted-checkout/not-built-and-not-proven.md`, and a dated
  note in `runtime-configuration.md`.

## What was run

- `just helm-check`: ok (lint, 4 renders, 26 guards, kubeconform 69 resources
  valid). The new step was seen **failing** with `configmap-checkout.yaml`
  removed (`rendered no ConfigMap vpay-checkout`) and passing with it back.
- `helm template` with a misspelt key (`primary_colour`), a colour without `#`
  and `allowed_methods: []`: each refused by the schema, naming the key.
- The default render still names no checkout object, and
  `ci/values-full.yaml` without the two values renders no `checkout-files`.
- One install into a kind cluster (kind's default node image), the released
  `vpay-checkout:0.20.0` image, `checkout.enabled` with `branding` and
  `config` set:
  - `GET /config/v1` reported `display_name`, `logo_url`, `primary_color`,
    `allowed_methods: [mtn_wallet, orange_wallet]` and `page_memory: false`
    as set; `/etc/vpay/checkout` held the two files.
  - `helm upgrade` with another `primary_color`: a new pod (new ReplicaSet)
    reported the new value.
  - `helm upgrade` with neither value: no ConfigMap, and `GET /config/v1`
    reported the page's defaults.
- `just fmt`: no change.

## `just ci`

Partly run, on an authoring machine with the pinned `cratestack` 0.20.4:

- `fmt-check`, `clippy` and `verify` (all 18 gates): **passed**.
- `test-rust`, `test-doc`, `verify-ignored`, `lint-web`, `test-web`,
  `audit-web` and `deny`: **not run to the end**. One run stopped when the disk
  filled during the test build, the next when the machine restarted. This
  change touches no Rust or TypeScript, so they are left to this PR's CI.

## What was not run

- No CI job installs the chart into a cluster; the kind run above is the only
  pod that has mounted these files from the chart, and no real deployment has
  run it.
- `just test-e2e` and `just test-storybook`: the page's code did not change.
