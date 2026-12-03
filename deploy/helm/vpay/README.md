# vpay Helm chart

Renders the vpay workloads and the Kubernetes objects around them: the API
server and the job worker always; the management tier, the checkout page and
the admin dashboard when their own `.enabled` flag says so.

`-server`, `-management` and `-worker` all run **one image**,
`ghcr.io/<ns>/vpay-server` — the worker Deployment passes `args: ["worker"]`
to it, and `-management` (ADR-0022, off by default) is the same `serve` mode
as `-server` with `deployment.surfaces` forced to `[management]` instead of
left absent. There were two images and two `images.*` value blocks for the
two Rust binaries until 2026-09-07 (issue #77); `images.worker` no longer
exists, and a values file that still sets it is refused by
`values.schema.json` rather than silently ignored.

**Read [Status](#status) before you install this.** Nothing in this chart has
ever been applied to a cluster, and no Prometheus has ever scraped a vpay
process. The listener its liveness probes point at does now exist — see
Status for what changed and what still has no evidence behind it.

---

## What it renders

| Object                    | Name                                                                     | Notes                                                                                                                                                                                                                                                                                                                                            |
| ------------------------- | ------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `Deployment`              | `<release>-server`                                                       | `server.replicaCount` (2 by default), or an HPA once `server.autoscaling.enabled` — see [ADR-0022](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0022-surface-isolation-and-independent-scaling.md)                                                                                                   |
| `Deployment`              | `<release>-worker`                                                       | `worker.replicaCount` (1); `strategy: Recreate`; the server image with `args: ["worker"]`                                                                                                                                                                                                                                                        |
| `Deployment`              | `<release>-management`                                                   | Optional (`management.enabled`, **false** by default) — the same image as `-server`, forced to `deployment.surfaces: [management]`; fixed replicas, never autoscaled                                                                                                                                                                             |
| `Deployment`              | `<release>-checkout`                                                     | Optional (`checkout.enabled`, **false** by default) — vpay's own payment page                                                                                                                                                                                                                                                                    |
| `Deployment`              | `<release>-dashboard`                                                    | Optional (`dashboard.enabled`, **false** by default) — the admin frontend                                                                                                                                                                                                                                                                        |
| `HorizontalPodAutoscaler` | `<release>-server`                                                       | Optional (`server.autoscaling.enabled`); bounded by the `"connection-budget"` guard                                                                                                                                                                                                                                                              |
| `Service`                 | `<release>`                                                              | ClusterIP, ports `http` (8080) and `metrics` (9090)                                                                                                                                                                                                                                                                                              |
| `Service`                 | `<release>-worker`                                                       | Headless, `metrics` only — exists so the worker can be scraped                                                                                                                                                                                                                                                                                   |
| `Service`                 | `<release>-management`                                                   | Optional; ports `http` and `metrics`, same shape as `<release>`'s                                                                                                                                                                                                                                                                                |
| `Service`                 | `<release>-checkout`                                                     | Optional; `http` only — the page emits no metrics                                                                                                                                                                                                                                                                                                |
| `Service`                 | `<release>-dashboard`                                                    | Optional; `http` only                                                                                                                                                                                                                                                                                                                            |
| `ServiceAccount`          | `<release>`                                                              | `automountServiceAccountToken: false`                                                                                                                                                                                                                                                                                                            |
| `PodDisruptionBudget`     | `<release>-server`                                                       | `minAvailable: 1`                                                                                                                                                                                                                                                                                                                                |
| `PodDisruptionBudget`     | `<release>-management`                                                   | Optional; `podDisruptionBudget.managementMinAvailable`                                                                                                                                                                                                                                                                                           |
| `ConfigMap`               | `<release>-config-overlay`                                               | Optional; the profile overlay, mounted with `subPath`                                                                                                                                                                                                                                                                                            |
| `ConfigMap`               | `<release>-server-config-overlay`, `<release>-management-config-overlay` | Only when `management.enabled`; each is `config.overlay` with `deployment.surfaces` forced apart — see `templates/configmap-overlay-split.yaml`                                                                                                                                                                                                  |
| `ConfigMap`               | `<release>-checkout`                                                     | Optional (`checkout.branding`, `checkout.config`); the checkout page's `branding.yaml` and `config.yaml`, mounted at `/etc/vpay/checkout`. Not rendered when both are empty                                                                                                                                                                      |
| `Ingress`                 | `<release>-api`                                                          | `/v1`, ingress-nginx annotations incl. `limit-rps`                                                                                                                                                                                                                                                                                               |
| `Ingress`                 | `<release>-token`                                                        | `/v1/oauth/token`, a tighter `limit-rps`                                                                                                                                                                                                                                                                                                         |
| `Ingress`                 | `<release>-provider`                                                     | `/provider`, the rail callback. **On by default** — its own object so it can carry its own `limit-rps` and `whitelist-source-range`                                                                                                                                                                                                              |
| `Ingress`                 | `<release>-checkout`                                                     | Optional; the payment page, on its own host or a path prefix                                                                                                                                                                                                                                                                                     |
| `HTTPRoute`               | `<release>`                                                              | Optional (`route.enabled`); **one** object, three or four rules — `/v1`, `/v1/oauth/token`, `/provider`, and `/dash/v1` once `management.enabled`                                                                                                                                                                                                |
| `HTTPRoute`               | `<release>-checkout`                                                     | Optional; the payment page, on its own hostname or a rewritten path prefix                                                                                                                                                                                                                                                                       |
| `NetworkPolicy`           | `<release>-server`, `<release>-worker`                                   | Optional, default-deny both directions                                                                                                                                                                                                                                                                                                           |
| `NetworkPolicy`           | `<release>-management`                                                   | Optional (also needs `management.enabled`); admits `networkPolicy.managementIngress.podSelector`, plus `….namespaceSelector` when set — deliberately NOT the ingress controller namespace                                                                                                                                                        |
| `NetworkPolicy`           | `<release>-server`                                                       | Optional; admits the ingress controller namespace, plus each `networkPolicy.serviceIngress.peers` entry (the service that calls `/svc/v1`, e.g. vaam)                                                                                                                                                                                            |
| `ServiceMonitor`          | `<release>-server`, `<release>-worker`, `<release>-management`           | Optional; needs the prometheus-operator CRDs. The management one also needs `management.enabled` (added 2026-09-16). There is deliberately **none** for `<release>-dashboard`: it is a Next.js app that exports no Prometheus metrics and whose Service carries no `metrics` port, so a monitor there would select a target that answers nothing |
| `PrometheusRule`          | `<release>`                                                              | Optional; **every threshold is proposed, every metric unemitted**                                                                                                                                                                                                                                                                                |

It renders **no Secret** and **no database**. See
[Secrets](#secrets-the-chart-creates-none) and [Postgres](#postgres).

## Install

```bash
# 1. The four Secrets this chart references but does not create.
kubectl create secret generic vpay-database \
  --from-literal=url='postgres://vpay:...@db.example:5432/vpay?sslmode=require'

kubectl create secret generic vpay-oauth-signing-key \
  --from-file=oauth-signing-key.pem=./oauth-signing-key.pem

# The signed /v1 transport's two Ed25519 response seeds (32 bytes, unpadded
# base64url, one line each). Generate them off-cluster, keep the .pub halves —
# merchants pin those — and NEVER reuse a throwaway key from `.e2e/`:
#   cargo xtask gen-envelope-key --out ./envelope --name current
#   cargo xtask gen-envelope-key --out ./envelope --name next
kubectl create secret generic vpay-envelope-keys \
  --from-file=envelope-current.seed=./envelope/current.seed \
  --from-file=envelope-next.seed=./envelope/next.seed

# One key per `${VAR}` in the baked config of the image you are deploying:
#   grep -o '${[A-Z_]*}' config/application.yml | sort -u
# Ten on this branch (2026-09-15): MERCHANT_WEBHOOK_SECRET, MTN_API_KEY,
# MTN_API_USER, MTN_DISBURSEMENT_API_KEY, MTN_DISBURSEMENT_API_USER,
# MTN_DISBURSEMENT_SUBSCRIPTION_KEY, MTN_SUBSCRIPTION_KEY, ORANGE_CLIENT_ID,
# ORANGE_CLIENT_SECRET, ORANGE_MERCHANT_KEY — the list grows as features land.
# The three MTN_DISBURSEMENT_* names arrived with `mtn_momo::refund` on
# 2026-09-15 and may be EMPTY, but must be present: unset is exit 78.
# `--from-env-file`, not `--from-literal`: a credential on a command line is
# in your shell history and in `ps` output. See
# docs/runbooks/rotate-rail-credentials.md §2.
umask 077 && : > rails.env && chmod 600 rails.env && "${EDITOR:-vi}" rails.env
kubectl create secret generic vpay-rails --from-env-file=rails.env
shred -u rails.env 2>/dev/null || rm -f rails.env

# 2. Render it and read it. This chart argues, in comments, for most of what
#    it does; the rendered output carries those comments.
helm template vpay deploy/helm/vpay -f my-values.yaml | less

# 3. Install.
helm upgrade --install vpay deploy/helm/vpay -f my-values.yaml
```

### Installing a released chart from the registry

Every `v*` tag also publishes this chart to `oci://ghcr.io/vaam-apps/charts/vpay`
(`publish-chart` in `.github/workflows/release.yml`; see
[docs/runbooks/release.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/runbooks/release.md) §8 for what
publishes it and when). That is a second way to get the chart, not a
replacement for the local-checkout path above — there is deliberately no
`edge` chart, so between releases (any commit that has not been tagged) the
local checkout is the only way to install this chart at all.

**`charts/vpay:0.2.1` was deleted from GHCR on 2026-09-20 — it was mislabelled
and unsigned, and nothing would ever have repaired it in place.** Run
`35491807158` (tag `v0.2.2`, 2026-09-20, `publish-chart`'s first real
execution) pushed it while `Chart.yaml`'s `version:` still read `0.2.1` but
`appVersion` had already moved to `0.2.2`, then failed at `cosign sign` with
`UNAUTHORIZED: unauthenticated: User cannot be authenticated with the token
provided` before it could sign the chart it had just pushed. It therefore
defaulted `images.*.tag` to a release it did not match, and carried no
signature to catch that with. The republish guard in release.md §8 keys on
the chart version being released, and the next release is `0.2.3` or later,
never `0.2.1` again — so it could never have been repaired by a re-run, and
the maintainer deleted that package version outright rather than leave it
published, unsigned and wrong. There is nothing at `charts/vpay:0.2.1` to
install, pull, or warn against any more.

**`charts/vpay:0.3.0` is a different story: it is the first chart release
that published and signed cleanly.** Run `35492982589` (tag `v0.3.0`,
2026-09-20, `chore: release master`) succeeded end to end — all fourteen
jobs green, including `publish-chart` — and `cosign download signature`
against `0.3.0`'s digest finds a signature. Be precise about what that
establishes: a signature exists and can be downloaded, not that anyone has
run `cosign verify` against it and confirmed the certificate identity or the
Rekor entry check out — see the note below the `cosign verify` example. See
[Status](#status).

```bash
# Chart version, not the app version and not the git tag: Chart.yaml's
# `version:`. release-please owns this line (since #225), the same way it
# already owned `appVersion:`, so the two move together with the tag by
# construction — a real release never republishes 0.2.1. 0.3.0 is published
# and a signature exists for it (run 35492982589), but `cosign verify` below
# has never actually been run against it by anyone — see the note under it.
VERSION=0.3.0

helm show chart oci://ghcr.io/vaam-apps/charts/vpay --version "$VERSION"
helm show values oci://ghcr.io/vaam-apps/charts/vpay --version "$VERSION"
helm template vpay oci://ghcr.io/vaam-apps/charts/vpay --version "$VERSION" \
  -f my-values.yaml | less
helm upgrade --install vpay oci://ghcr.io/vaam-apps/charts/vpay --version "$VERSION" \
  -f my-values.yaml
```

`helm search` will not find any of this. An OCI registry carries no
`index.yaml` for `helm search repo` or `helm search hub` to read, so there is
no index to search — you either already have the chart's coordinates and
version (above), or you read them off a release.

Verify the signature before you trust a pull — same certificate identity as
the images, tightened to tags only, because a tag is the only thing that
publishes a chart at all (there is no `edge` chart to loosen the regexp for,
unlike the image example in release.md §3):

```bash
IMAGE=ghcr.io/vaam-apps/charts/vpay:<VERSION>

cosign verify \
  --certificate-identity-regexp '^https://github\.com/vaam-apps/vpay/\.github/workflows/release\.yml@refs/tags/v.*$' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  "$IMAGE"
```

Nobody has actually run this command against a vpay chart and had it
succeed. `0.2.1` was unsigned, and it would have failed outright — moot now,
since that package version was deleted from GHCR on 2026-09-20 (see
[Install](#install)). `0.3.0` is the only version left, and it has a
signature — `cosign sign` reported success in run `35492982589` and `cosign
download signature` finds it — but `cosign verify` itself has never
completed against it: it was attempted from an authoring machine and could
not reach sigstore's TUF CDN (`tuf-repo-cdn.sigstore.dev`, `dial tcp:
connect: connection refused`, twice). So what is established for `0.3.0` is
that a signature exists and can be downloaded, not that the Fulcio
certificate identity or the Rekor entry check out — this command is still
written from Fulcio's documented identity format, not from a certificate
anyone has read. Read [Status](#status) before you rely on any of this.

A minimal real `my-values.yaml`:

```yaml
images:
  # One image for both backend workloads — pin it by digest for a real
  # deployment. There is no `images.worker` (issue #77, 2026-09-07).
  server: { digest: "sha256:<64 hex>" }

config:
  profile: production
  createOverlayConfigMap: true
  overlay: |
    deployment:
      name: vpay
      livemode: true
      public_base_url: https://api.vpay.example
    providers:
      - code: mtn_momo
        host: { url: https://proxy.momoapi.mtn.com, label: mtn-production }
        currency: XAF
        settings:
          subscription_key_header: Ocp-Apim-Subscription-Key
          target_environment: mtncameroon
          api_user: ${MTN_API_USER}
        credentials:
          subscription_key: ${MTN_SUBSCRIPTION_KEY}
          api_key: ${MTN_API_KEY}
    # ... and the rest of the deployment's configuration

ingress:
  enabled: true
  host: api.vpay.example

networkPolicy:
  enabled: true
  database:
    cidrs: ["10.0.4.7/32"]
```

### As a dependency of another chart

A wrapper chart can list this one under `dependencies:`. Helm then hands the
parent's `global` values to every subchart and validates them against that
subchart's `values.schema.json`, so the schema lists `global` (an object, any
keys). It did not until [#269](https://github.com/vaam-apps/vpay/issues/269):
every parent failed `helm lint` and `helm template` with `additional properties
'global' not allowed`, including one whose `values.yaml` was empty, because
Helm adds the key itself (measured on Helm 3.16.1 and 4.0.0).

**`global` has no effect here.** Nothing in this chart reads `.Values.global`,
so a value set there changes no rendered object. Configure vpay from the
parent under the `vpay:` key. Every other unknown key — at the top level or
under `vpay:` — is still refused, which is the schema's job.

`deploy/helm/fixtures/wrapper` is a real parent chart that depends on this one
by `file://` path and sets `global`; `just helm-check` lints and renders it. The
fixture exercises the `file://` dependency only. Nobody has installed the
published OCI chart as a dependency from a registry in this repository.

## Two things about configuration that will bite you

**1. The overlay is mounted with `subPath`, and it must be.** `backends/Dockerfile`
bakes the whole `config/` directory into the image at `/config`. Mounting a
ConfigMap _at_ `/config` replaces that directory, the baked
`application.yml` disappears, and the process exits 78 complaining about a
file it can no longer see. The chart therefore mounts a single file at
`/config/application-<profile>.yml`.

The consequence is that the mounted file does **not** update when the
ConfigMap changes. That is fine — ADR-0003 has no hot reload anyway — and the
chart puts a `checksum/config-overlay` annotation on both pod templates so an
overlay edit becomes a rolling restart instead of a silent no-op.

**2. A missing or wrong-named overlay is not an error to the process.**
`Config::load_with_env` merges the overlay only `if overlay_path.is_file()`.
A deployment that typos `config.profile` boots happily on the image's baked
sandbox configuration — placeholder merchant keys, WireMock rail hosts — and
says nothing. The `overlay-empty` guard catches the case where you asked for a
ConfigMap and gave it no content; nothing can catch a profile typo, so check
`kubectl exec`… except there is no shell in the image. Check the rendered
mount path against `VPAY_PROFILE` before you install.

**The OP's issuer comes from the overlay**, as `deployment.public_base_url`.
There is no environment variable for it: step-6 decision (7) removes the inert
`--public-base-url` flag, and YAML is the only spelling that ever worked.

## Secrets: the chart creates none

Four Secrets must exist in the release namespace before install.

| Value                                                | Default name                                                          | Shape                                                                                                           | Consequence if wrong            |
| ---------------------------------------------------- | --------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- | ------------------------------- |
| `database.existingSecret` / `.existingSecretKey`     | `vpay-database` / `url`                                               | one key holding a full `postgres://` URL                                                                        | both Deployments fail to start  |
| `signingKey.existingSecret` / `.key`                 | `vpay-oauth-signing-key` / `oauth-signing-key.pem`                    | PEM RSA private key (PKCS#8 or PKCS#1)                                                                          | the server Deployment exits 78  |
| `envelopeKeys.existingSecret` / `.current` / `.next` | `vpay-envelope-keys` / `envelope-current.seed` / `envelope-next.seed` | two keys, each a 32-byte Ed25519 seed as unpadded base64url; different keys                                     | the server Deployment exits 78  |
| `rails.existingSecret`                               | `vpay-rails`                                                          | one key per `${VAR}` in the deployed image's `config/application.yml` — read it at upgrade time, the list grows | exit 78 on **both** Deployments |

The signing key is mounted on the **server Deployment only**. The worker
issues no token and reads no key, and mounting the Secret there would widen
its blast radius for no capability.

It is worth being exact about what changed on 2026-09-07 (issue #77). Two
images ago, `vpay-worker-bin` did not accept `--oauth-signing-key-file` at
all — the flag did not exist on that binary. Now one binary serves both
roles, so the flag exists, and **both spellings of "hand the worker the key"
are still refused**: `vpay-server worker --oauth-signing-key-file …` by clap
(the flag is not on the subcommand), and `vpay-server
--oauth-signing-key-file … worker` by `vpay_config::cli`'s `SERVE_ONLY_FLAGS`
check, which clap's derive cannot express. The second spelling parsed and was
read by nothing for the length of one review pass, and was closed in it.

That is defence in depth and not the guarantee. `VPAY_OAUTH_SIGNING_KEY_FILE`
in the _environment_ is still ignored rather than refused, deliberately — a
shared env block must not `CrashLoopBackOff` a worker — so a flag naming a
path is not what keeps the key away. **The volume list in
`deployment-worker.yaml` is**, and this chart sets no
`VPAY_OAUTH_SIGNING_KEY_FILE` on the worker either.

The rail Secret is projected with `envFrom.secretRef`, so `kubectl describe pod`
shows the variable _names_ and never the values.

### `signingKey.defaultMode` is `0440`, not `0400`

A Secret volume in a pod with `fsGroup` set is owned by `root:<fsGroup>`, and
these pods run as UID 65532. `0400` leaves the file readable by root alone —
i.e. unreadable by the only process in the image, which then exits 78 naming a
file it can see and cannot open. The group read bit is what makes it work.

This is reasoned from Kubernetes' documented ownership rule for projected
Secret volumes. **It has not been observed in a running pod**, because no pod
has run. The step-6 design document says `0400`; this is a deliberate
departure from it and the reason is above.

### Signing-key rotation

Rotation is **restart-based**: `TokenManager` holds one key for the life of the
process. Update the Secret, then `kubectl rollout restart deploy/<release>-server`.

**Rolling back to a retired `kid` crash-loops with exit 78**, not 69 —
`DbError::SigningKeyRetired`. Roll forward, never back.

## Egress to the staff identity provider under `networkPolicy`

vpay can let dashboard staff sign in through an external OpenID Connect provider
(ADR-0030), served with `human_login` where the overlay writes `staff_auth.sso`
([the flow](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/dashboard-auth/sso.md)). **The provider block is configured in the
profile overlay, not in a value of this chart**: the overlay is opaque text to
Helm, and this chart templates nothing for `staff_auth.sso` itself. The one
thing it does carry is the dashboard's side of the same setting,
`dashboard.ssoIssuer` (below). What the chart does
own is the one consequence for the network: the pod that serves `/dash/v1` now
makes outbound HTTPS to the provider (discovery, JWKS, token endpoint) — `-management`
when `management.enabled`, otherwise `-server`. No vpay process called anything
but the rails before.

Read from `templates/networkpolicy.yaml` and `templates/_egress.tpl`, not
observed on a cluster:

- All three policies (`-server`, `-worker`, `-management`) get the same shared
  egress rules (`vpay.egressRules`): DNS, Postgres, and — while
  `networkPolicy.railsEgress.enabled` is true, its default — TCP 443 to
  `0.0.0.0/0` **minus** `railsEgress.except` (RFC1918 and `169.254.0.0/16`).
  So **a public IdP on 443 is already reachable** from the pod that needs it,
  and needs nothing added.
- **An IdP on a private address or in the cluster is not**: those ranges are
  excluded on purpose. Neither is an IdP on a non-443 port, nor any IdP when
  `railsEgress.enabled` is false (then the management tier has no 443 egress at
  all, and sign-in would fail at discovery with the policy as the only clue).
- For those cases set `networkPolicy.idpEgress` — the shape of
  `networkPolicy.database` (`cidrs`, or `namespace` + `podSelector`, plus
  `port`). It renders onto the pod that serves `/dash/v1` only: `-management`
  when `management.enabled`, else `-server`; **never `-worker`, and not
  `-server` once the tiers are split**. Peers are named destinations; there is
  no wildcard form, so it does not reopen the metadata endpoint or the VPC at
  large. `values.schema.json` refuses `0.0.0.0/0`, `::/0` and anything under
  `169.254.`; it cannot tell a too-wide block such as `10.0.0.0/8` from a
  right one. Empty (the default) renders nothing — it is "no extra peers", not
  a switch.

```yaml
networkPolicy:
  idpEgress:
    cidrs: ["10.20.0.5/32"]              # a private-address IdP, or:
    # namespace: keycloak                # an in-cluster one
    # podSelector: { app.kubernetes.io/name: keycloak }
    port: 8443                           # default 443
```

The dashboard's pods have no NetworkPolicy in this chart, so the browser-side
redirect and the dashboard's own calls are unaffected by any of this.

## Postgres

There is none in this chart, deliberately (step-6 decision (9)). `DATABASE_URL`
comes from `database.existingSecret` and from nowhere else.

**CloudNativePG** is the documented in-cluster alternative and is deliberately
_not_ templated here. If you want it, install the operator and a `Cluster`
separately, then point `database.existingSecret` at the Secret CNPG generates
(`<cluster>-app`, key `uri`):

```yaml
database:
  existingSecret: vpay-pg-app
  existingSecretKey: uri
networkPolicy:
  database:
    namespace: vpay
    podSelector:
      cnpg.io/cluster: vpay-pg
```

The reason it is not in this chart: backup, PITR and the restore drill are the
obligations ADR-0013 records, and a chart that templates a database implies it
owns them. A managed instance's provider owns them, and CNPG's
`barmanObjectStore` is a configuration decision that belongs with whoever
operates the cluster — not with an `if .Values.postgresql.enabled` in a
payment gateway's chart.

## Guards

The chart refuses to render on a combination of values that is well-typed and
still cannot work. Each guard calls Helm's `fail`, so `helm lint`,
`helm template`, `helm install` and `helm upgrade` all abort, and each message
names itself so a test can assert _which_ one fired:

```text
Error: execution error at (vpay/templates/deployment-server.yaml:1:4):
vpay chart guard "grace-period": terminationGracePeriodSeconds is 25 but
shutdownGraceSeconds is 25; the kubelet would SIGKILL the process while it is
still draining in-flight work. Set terminationGracePeriodSeconds to at least 30.
```

| Guard                               | Fires when                                                                                                                                                                                                                               | Why it matters                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ----------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `grace-period`                      | `terminationGracePeriodSeconds < shutdownGraceSeconds + 5`                                                                                                                                                                               | The kubelet kills the process mid-drain; every rolling update truncates in-flight work                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `database-secret`                   | either `database.existingSecret` / `.existingSecretKey` is empty                                                                                                                                                                         | `DATABASE_URL` has no other source and the chart creates no Secret                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `envelope-keys-secret`              | `envelopeKeys.existingSecret`, `.current` or `.next` is empty, or `current` and `next` name the same key                                                                                                                                 | `vpay-server` exits 78 (and refuses an identical pair at boot); a chart-generated key would sign answers no client pinned                                                                                                                                                                                                                                                                                                                                                                                  |
| `signing-key-secret`                | either `signingKey.existingSecret` / `.key` is empty                                                                                                                                                                                     | `vpay-server` exits 78; a chart-generated key would mint tokens other replicas cannot verify                                                                                                                                                                                                                                                                                                                                                                                                               |
| `rails-secret`                      | `rails.existingSecret` is empty                                                                                                                                                                                                          | An unresolved `${VAR}` is exit 78 on **both** binaries. The guard checks a Secret is named, never which keys are in it — that list is the image's, not the chart's                                                                                                                                                                                                                                                                                                                                         |
| `image-digest-format`               | a digest is set and is not `sha256:` + 64 hex                                                                                                                                                                                            | A truncated digest fails at image pull, in the cluster, not here                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `worker-replicas`                   | `worker.replicaCount < 1`                                                                                                                                                                                                                | No job is claimed; intents sit in `processing` while everything reports healthy                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `pdb-minavailable`                  | `podDisruptionBudget.minAvailable >= server.replicaCount` (or `>= server.autoscaling.minReplicas` once that is enabled); same check for `podDisruptionBudget.managementMinAvailable` against `management.replicaCount`                   | No voluntary eviction is ever allowed, so node drains hang for ever                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `observability-port`                | `observability.port` equals `server.port` or `service.port`                                                                                                                                                                              | Publishes `/metrics` on the Ingress-facing port                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `rate-limit-ordering`               | token or provider `limitRps` > api `limitRps`, or any is ≤ 0                                                                                                                                                                             | Inverts the whole reason there are separate Ingress objects; nginx treats ≤ 0 as no limit at all. `/provider` joined it 2026-09-11 — it is the **unauthenticated** surface and the one with no in-process limit                                                                                                                                                                                                                                                                                            |
| `ingress-host`                      | ingress enabled with an empty host, or TLS enabled with neither issuer nor secret                                                                                                                                                        | A host-less rule answers for other applications' hostnames; a TLS block nothing populates serves the controller's default certificate                                                                                                                                                                                                                                                                                                                                                                      |
| `route-attachment`                  | route enabled with no `parentRefs`, a `parentRef` with no `name`, or no hostname after the `ingress.host` fallback                                                                                                                       | An HTTPRoute with no parent is accepted, listed by `kubectl`, and routes nothing; a hostname-less one answers for other applications' hostnames                                                                                                                                                                                                                                                                                                                                                            |
| `route-rate-limit`                  | route enabled, no `ExtensionRef` filter on the token rule, and no `route.rateLimitedBy`                                                                                                                                                  | Gateway API has no portable rate limit, so ADR-0009's assumption would be dropped in silence — see [Gateway API](#gateway-api)                                                                                                                                                                                                                                                                                                                                                                             |
| `provider-callback-routable`        | routing enabled with the `/provider` rule off and no `servedElsewhere`; that sentence contradicted by `config.overlay`; or the rule pointed anywhere but `/provider` or `/`                                                              | Every MTN MoMo and Orange Money callback gets the controller's 404 — vpay never receives it, logs nothing, and settlement silently degrades to the poll ladder — see [The rail callback](#the-rail-callback)                                                                                                                                                                                                                                                                                               |
| `overlay-empty`                     | overlay ConfigMap requested with empty content, or an empty profile                                                                                                                                                                      | The process treats an empty overlay as success and runs on baked sandbox placeholders                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `dashboard-public-origin`           | `dashboard.enabled: true` with `dashboard.publicOrigin` empty; or set to something that is not `scheme://host[:port]` — a bare hostname, a path, a trailing slash                                                                        | Every server action on the dashboard compares its `Origin` header against this value byte for byte after normalisation; empty falls back to `Host` (wrong behind a proxy that rewrites it), and anything malformed never matches — either way every action is refused                                                                                                                                                                                                                                      |
| `connection-budget`                 | `server.autoscaling.enabled: true` with `database.maxConnections` unset (`0`); or `(server.autoscaling.maxReplicas + management.replicaCount + worker.replicaCount) * 10` above `database.maxConnections - database.reservedConnections` | ADR-0022's load-bearing guard: every replica holds a pool of up to `vpay_db::pool::MAX_CONNECTIONS` (10) Postgres connections, and an HPA can reach `maxReplicas` on its own — this is what stops that from quietly exhausting the database's connection budget                                                                                                                                                                                                                                            |
| `checkout-not-templated-by-default` | `checkout.ingress.enabled` or `checkout.route.enabled` with `checkout.enabled: false`                                                                                                                                                    | Routing to a Service the chart did not template: a 503 on the payment page, found by a payer                                                                                                                                                                                                                                                                                                                                                                                                               |
| `checkout-templated-when-enabled`   | enabled with no `publicApiUrl`; or an Ingress/HTTPRoute with neither host nor `path`, or with both; or TLS with nothing to populate the Secret; or a route with no `parentRefs`                                                          | The app throws on a missing `NEXT_PUBLIC_VPAY_API_URL`, so the pod starts and never passes readiness; a host-less rule answers for other applications; a payer's session credential rides in that URL's fragment                                                                                                                                                                                                                                                                                           |
| `networkpolicy-database`            | NetworkPolicy enabled with no database destination, or with two                                                                                                                                                                          | Locks the server away from its own database, and the symptom blames the database                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `networkpolicy-management-ingress`  | `networkPolicy.enabled` and `management.enabled` both true with `networkPolicy.managementIngress.podSelector` empty                                                                                                                      | An empty `podSelector` in a NetworkPolicy peer matches **every pod in the namespace**, so ADR-0022 §5's "admit only the dashboard" rule would admit the whole namespace to `/dash/v1` while reading as though it admits one workload                                                                                                                                                                                                                                                                       |
| `networkpolicy-management-route`    | `route.enabled`, `management.enabled` and `networkPolicy.enabled` all true with `networkPolicy.managementIngress.namespaceSelector` empty                                                                                                | The release publishes a `/dash/v1` HTTPRoute rule at a Gateway **and** renders a `-management` policy whose only traffic-port peer is a bare `podSelector` — which matches this namespace only, while a Gateway runs in its own. `helm upgrade` is green, every object healthy, and the CNI drops every `/dash/v1` request. Does **not** decide whether the tier should face the public gateway (ADR-0022 § "Left to the maintainer" item 3) — it refuses the state in which the chart claims both answers |
| `networkpolicy-service-ingress`     | `networkPolicy.enabled` with a `networkPolicy.serviceIngress.peers` entry that selects nothing in particular (empty `podSelector` or `namespaceSelector`, no `ipBlock`)                                                                  | Such a peer matches every pod in the namespace (or cluster), so `-server` would admit them all to `/svc/v1` while reading as though it admits one service                                                                                                                                                                                                                                                                                                                                                  |
| `worker-concurrency-pool`           | `worker.concurrency` above 5                                                                                                                                                                                                             | `vpay-server worker` refuses it at boot (exit 78, issue #63): its pool holds 10 connections and one webhook fan-out can hold two. Without the guard the release installs and CrashLoopBackOffs — including on a `helm upgrade` of a working one. The 5 is a literal here; the pool size is a constant in the image, and the chart exposes none                                                                                                                                                             |
| `rails-egress-except`               | `networkPolicy.egress.rails` names a CIDR the `except` list does not fit inside                                                                                                                                                          | _This row and the one below were missing from this table until 2026-09-10; both guards have existed and fired since 2026-09-03_                                                                                                                                                                                                                                                                                                                                                                            |
| `extra-env-collision`               | `server.extraEnv` / `worker.extraEnv` / `checkout.extraEnv` sets a name the chart already sets                                                                                                                                           | Kubernetes keeps the last entry with a given name, so the chart's own value is silently replaced                                                                                                                                                                                                                                                                                                                                                                                                           |

`deploy/helm/vpay/ci/guards/<guard>.yaml` is one values file per guard, each
violating exactly that guard. `just helm-check` renders each and fails unless
the render fails _with that guard's name in the message_ — so a guard that
stops firing, or a message that stops naming itself, fails CI. Verified by
disabling a guard and watching the check fail (2026-09-03).

A guard that refuses more than one shape gets more than one fixture:
`<guard>.<n>.yaml`, whose suffix the harness strips before checking the
message, so `connection-budget.2.yaml` must still fail with
`guard "connection-budget"` — the suffix buys a second fixture, never a
second name. `connection-budget` is the first to use it (added 2026-09-16):
`.yaml` covers an unset `database.maxConnections`, `.2.yaml` covers the
arithmetic direction, `(maxReplicas + management + worker) * 10` over the
budget, which ADR-0022's acceptance checklist asks for and which until then
had been checked by hand once and by nothing since. The distinct-guard count
is asserted against the expected list as well as the file count, so a
variant cannot quietly stand in for a missing guard. Verified 2026-09-16 by
mutating the variant twice: made to render successfully it fails as
`fixture 'connection-budget.2' did not fire`; made to trip
`worker-replicas` instead it fails as `not with guard 'connection-budget'`.

`values.schema.json` is separate and does a different job: it checks _shape_
(types, enums, unknown keys) before a template renders. Semantics live in the
guards, so the error can explain the consequence.

## The checkout page and the dashboard are both deployed by this chart

Until ADR-0022 (2026-09-16) these behaved in opposite ways, and this section
said so at length: `checkout.enabled` templated a real Deployment,
`dashboard.enabled: true` was a named template failure (`"dashboard-not-templated"`,
retired the same day). Both are templated-when-enabled now, for the same
reason — the evidence exists for both images.

`vpay-checkout` and `vpay-dashboard` are templated when enabled because each
image's `runner`/`checkout` stage declares the numeric `USER 1000:1000`, has
been built from a clean context, and was run with `--read-only --tmpfs /tmp --user 1000:1000`,
answering `GET /healthz` 200 in that state (`vpay-dashboard`'s own
`app/healthz/route.ts` did not exist before ADR-0022's Dockerfile-hardening
commit added it alongside the `HEALTHCHECK` that needed it). That is what
each Deployment's `readOnlyRootFilesystem` and single `emptyDir` on `/tmp` are
derived from. Each Deployment's `runAsNonRoot` (with no UID of its own: the
image is the single source of truth) depends on the image's `USER` being
**numeric**: the kubelet refuses `runAsNonRoot: true` against a named user
(`container has runAsNonRoot and image has non-numeric user (node), cannot
verify user is non-root`). Until 2026-10-18 both stages said `USER node`, and
the `docker run` evidence above could not catch that, because `docker run`
performs no such check; observed on a real cluster that day with chart 0.6.0
and `dashboard.enabled: true`. Both stages now say `USER 1000:1000`.

**No POD has ever run**, for either. A container under `docker run` is not a
Kubernetes Pod; the probe thresholds, the resource numbers and the routing
objects are reasoned from the image and from Kubernetes' documented
behaviour, like the rest of this chart. What is new is only that each
_container_ has been observed under `docker run` with a read-only root and a
`/tmp` tmpfs. It has **not** been observed passing the kubelet's
`runAsNonRoot` check, which `docker run` does not make.

Off by default, and for `checkout` that is a complete deployment rather than
a missing one: `checkout.public_base_url` is optional in vpay's own config,
and without it `POST /v1/checkout/sessions` answers `checkout_not_configured`
rather than minting a `url` that resolves to nothing. For `dashboard` it is
the fail-closed default any new capability gets in this chart: a deployment
with no admin frontend is exactly as complete as one was before ADR-0022.

The path-prefix Ingress shape (`checkout.ingress.path`) is templated and has
**not** been run by anyone. The app's routes are `/c/…`, `/e/…` and `/healthz`
at the root and it is not `basePath`-aware, so a prefix needs a controller
rewrite that this chart deliberately leaves to
`checkout.ingress.annotations` — the correct value depends on your controller.
Prefer `checkout.ingress.host`.

### The checkout page's branding and settings

The page reads two files at start, `branding.yaml` and `config.yaml`
([docs/flows/hosted-checkout/runtime-configuration.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/hosted-checkout/runtime-configuration.md)).
`checkout.branding` and `checkout.config` write them into one ConfigMap,
`<release>-checkout`, mounted at `/etc/vpay/checkout`, the page's default
paths:

```yaml
checkout:
  branding:
    display_name: Vaam Payments
    logo_url: https://cdn.example/logo.svg
    primary_color: "#f3c623"
    support_contact: support@vaam.example
  config:
    allowed_methods: [mtn_wallet, orange_wallet]
    features:
      page_memory: true
```

`checkout.config` is the file's `checkout:` section; the chart adds that key.
Both are empty by default, and then nothing is rendered or mounted, so the page
uses its built-in defaults as it did before. A file whose value is empty is
left out of the ConfigMap. The schema names the keys the page reads, so a
misspelt key fails at render; the page still re-checks every value at start.
An edit to either changes the pod's `checksum/checkout-files` annotation, which
rolls the page, since it reads the files only once.

The dashboard is reached differently: this chart templates no Ingress or
HTTPRoute for it at all. `-dashboard`'s own BFF (`app/api/dash/*`) reaches
`/dash/v1` server-side, over the in-cluster Service (`dashboard.apiUrl`,
defaulting to `-management`'s Service once `management.enabled`, or to the
single `-server` Service otherwise) — a browser never holds a `/dash/v1`
credential, so the dashboard's own page has no reason to be reachable through
the same public routing `/v1` uses, and an operator who does want it public
fronts `-dashboard`'s Service with their own Ingress/HTTPRoute or a separate
chart.

### `dashboard.publicOrigin`, required since the Deployment exists

Added 2026-09-10 (issue #88 item 4), read by nothing here until ADR-0022. The
dashboard refuses any server action whose `Origin` is not
`VPAY_DASHBOARD_PUBLIC_ORIGIN`; Next's own check compares `Origin` against
`X-Forwarded-Host`, which is two caller-supplied values agreeing whenever the
caller wants them to. Unset, the app falls back to comparing the `Host`
header — never `X-Forwarded-Host`, so still stronger than Next's, and
**wrong behind a proxy that rewrites `Host`**, where every action is refused.

**Required when `dashboard.enabled` is true** (the `"dashboard-public-origin"`
guard, which also still checks the SHAPE of a value written ahead of turning
the dashboard on) — the follow-up this section promised for months, landing
in the same commit as the Deployment: a default here would be an operator's
action silently refused in production, discovered from a payer's or a staff
member's side rather than an install-time error.

### The dashboard's sign-in: four values, and the overlay text they must equal

Added with VPA-5c. The dashboard application signs a staff member in only where
vpay serves the `human_login` method
([the flow](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/dashboard-auth/human-login.md)), and it is told
how by four environment variables that this chart now renders from values:

| Value                   | Variable                      | Must equal, in the overlay                                                 |
| ----------------------- | ----------------------------- | -------------------------------------------------------------------------- |
| `dashboard.clientId`    | `VPAY_DASHBOARD_CLIENT_ID`    | `dashboard_client.client_id`                                               |
| `dashboard.redirectUri` | `VPAY_DASHBOARD_REDIRECT_URI` | one of `dashboard_client.redirect_uris`, byte for byte                     |
| `dashboard.scope`       | `VPAY_DASHBOARD_SCOPE`        | `dashboard_client.scope`                                                   |
| `dashboard.ssoIssuer`   | `VPAY_DASHBOARD_SSO_ISSUER`   | `staff_auth.sso.issuer`, optional: without it `/login` draws no SSO button |

- **Each is written only when set.** That keeps a release that sets none of them
  rendering the same Deployment it did before; the app would treat an empty value
  as absent anyway (`present()` in `src/config/settings.ts` trims and reads `""`
  as missing). `just helm-check` renders both shapes and fails on either
  direction (the Deployment carries the four from `ci/values-full.yaml`, and none
  when `enabled` is the only thing set).
- **Helm cannot check the other half.** The overlay is opaque text to it, so a
  `redirectUri` that is not in `dashboard_client.redirect_uris` is not a template
  error but a sign-in that fails, and **a mismatched value is not named on
  `/login`**: the person gets through both factors and then sees "Signed in, but
  not authorised" on `/`, with vpay's sentence and a request id, because it is
  the mint that vpay refuses. Setting only some of the three is a different
  state and the app does say so: `/login` lists the variables that are missing
  and renders no form. Neither is a release that fails to roll out.
- **All three empty is a legal release** and the right one where vpay does not
  serve `human_login`: `/login` then says the console signs in with a paired key.
- **`redirectUri` is never visited.** The dashboard's own server follows the
  authorize redirect, so no route exists at that path and nothing is missing.
  `staff_auth.sso.redirect_uri` is a different string, and a visited one:
  `<dashboard.publicOrigin>/api/auth/sso/callback`, listed at the provider.
- **The cookies are `__Host-` prefixed and `Secure`.** A browser keeps them over
  `https`, and over `http` only on `localhost`; behind any other plain-`http`
  origin the sign-in succeeds and does not stick (`NOTES.txt` says so when
  `publicOrigin` starts with `http://`).
- **Upgrading.** Before this, an operator could only set these through
  `dashboard.extraEnv`. Move them to the values above and delete them from
  `extraEnv`: Kubernetes keeps the last entry of a duplicate name, and
  `dashboard.extraEnv` is appended last. The dashboard has no reserved-name
  guard (`extra-env-collision` covers `server`, `worker` and `checkout`).
- **Nothing here has been applied to a cluster**, like every other value in this
  chart: the evidence is `helm lint`, `helm template` and `kubeconform`.

## Values

Every key, with its default. `values.yaml` carries the same information plus
the reasoning; this table is maintained by hand and can drift from it.

### Naming

| Key                 | Default | Meaning                                     |
| ------------------- | ------- | ------------------------------------------- |
| `nameOverride`      | `""`    | Overrides the chart name in generated names |
| `fullnameOverride`  | `""`    | Overrides the full resource name outright   |
| `commonLabels`      | `{}`    | Labels added to every object                |
| `commonAnnotations` | `{}`    | Annotations added to every object           |

### Images

| Key                      | Default         | Meaning                                                                           |
| ------------------------ | --------------- | --------------------------------------------------------------------------------- |
| `images.registry`        | `ghcr.io`       | Registry host                                                                     |
| `images.namespace`       | `vaam-apps`     | Registry namespace/owner                                                          |
| `images.pullPolicy`      | `IfNotPresent`  |                                                                                   |
| `images.pullSecrets`     | `[]`            | `imagePullSecrets` entries; empty is right for a public package                   |
| `images.server.name`     | `vpay-server`   |                                                                                   |
| `images.server.tag`      | `""`            | Empty means `.Chart.AppVersion`                                                   |
| `images.server.digest`   | `""`            | When set, wins over the tag: `repo@sha256:…`. **Both** backend Deployments use it |
| `images.checkout.name`   | `vpay-checkout` | Only read when `checkout.enabled`                                                 |
| `images.checkout.tag`    | `""`            |                                                                                   |
| `images.checkout.digest` | `""`            |                                                                                   |

### Workloads

| Key                                                                                    | Default                                 | Meaning                                                                                                                                                                                                                                        |
| -------------------------------------------------------------------------------------- | --------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `server.replicaCount`                                                                  | `2`                                     |                                                                                                                                                                                                                                                |
| `server.port`                                                                          | `8080`                                  | `VPAY_BIND`                                                                                                                                                                                                                                    |
| `server.resources`                                                                     | `100m` / `128Mi` request, `256Mi` limit | **Placeholders, not measurements** — nothing has profiled either binary's RSS                                                                                                                                                                  |
| `server.podAnnotations`                                                                | `{}`                                    |                                                                                                                                                                                                                                                |
| `server.nodeSelector` / `.tolerations` / `.affinity`                                   | empty                                   | Scheduling pass-throughs                                                                                                                                                                                                                       |
| `server.extraEnv`                                                                      | `[]`                                    | Extra core/v1 `EnvVar` objects                                                                                                                                                                                                                 |
| `worker.replicaCount`                                                                  | `1`                                     | >1 is safe: jobs are leased with `FOR UPDATE SKIP LOCKED`                                                                                                                                                                                      |
| `worker.concurrency`                                                                   | `4`                                     | `VPAY_WORKER_CONCURRENCY`; `vpay-server worker` refuses 0, and refuses anything above **5** — `vpay_db::MAX_CONNECTIONS / 2` (issue #63, `worker-concurrency-pool` guard). More throughput is more `worker.replicaCount`, not more concurrency |
| `worker.resources`                                                                     | as server                               | Same caveat                                                                                                                                                                                                                                    |
| `worker.podAnnotations` / `.nodeSelector` / `.tolerations` / `.affinity` / `.extraEnv` | empty                                   |                                                                                                                                                                                                                                                |
| `shutdownGraceSeconds`                                                                 | `25`                                    | `VPAY_SHUTDOWN_GRACE_SECONDS`                                                                                                                                                                                                                  |
| `terminationGracePeriodSeconds`                                                        | `35`                                    | Must exceed the above by ≥ 5 (`grace-period` guard)                                                                                                                                                                                            |

No CPU limit is set, deliberately: throttling a process whose latency is
dominated by an outbound rail call buys nothing and hides everything. There is
no HPA either — nothing has measured what would drive one.

### Config

| Key                             | Default                   | Meaning                                                                  |
| ------------------------------- | ------------------------- | ------------------------------------------------------------------------ |
| `config.profile`                | `sandbox`                 | `VPAY_PROFILE`; selects a _file_, never a code path                      |
| `config.path`                   | `/config/application.yml` | The baked base config; changing this is almost certainly wrong           |
| `config.createOverlayConfigMap` | `false`                   | Render the overlay ConfigMap                                             |
| `config.overlay`                | `""`                      | The overlay's YAML content; where `dashboard:` and `service_clients:` go |

### Secrets

| Key                              | Default                                        | Meaning                                                                                                                                        |
| -------------------------------- | ---------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| `database.existingSecret`        | `vpay-database`                                |                                                                                                                                                |
| `database.existingSecretKey`     | `url`                                          |                                                                                                                                                |
| `signingKey.existingSecret`      | `vpay-oauth-signing-key`                       | Server only                                                                                                                                    |
| `signingKey.key`                 | `oauth-signing-key.pem`                        |                                                                                                                                                |
| `signingKey.mountPath`           | `/secrets/oauth-signing-key.pem`               | Becomes `VPAY_OAUTH_SIGNING_KEY_FILE`                                                                                                          |
| `signingKey.defaultMode`         | `0440` (288)                                   | See above — **not** `0400`                                                                                                                     |
| `envelopeKeys.existingSecret`    | `vpay-envelope-keys`                           | Server only; the worker refuses both flags                                                                                                     |
| `envelopeKeys.current` / `.next` | `envelope-current.seed` / `envelope-next.seed` | Keys of the Secret; mounted under `envelopeKeys.mountPath` (`/secrets/envelope`) and become `VPAY_ENVELOPE_SIGNING_KEY_FILE` / `..._NEXT_FILE` |
| `envelopeKeys.defaultMode`       | `0440` (288)                                   | For the reason `signingKey.defaultMode` is, above                                                                                              |
| `rails.existingSecret`           | `vpay-rails`                                   | Projected with `envFrom` onto both workloads                                                                                                   |

### Observability

| Key                                             | Default    | Meaning                                                              |
| ----------------------------------------------- | ---------- | -------------------------------------------------------------------- |
| `observability.port`                            | `9090`     | `--observability-bind`; bound by both Deployments                    |
| `observability.livenessPath`                    | `/livez`   | Static `ok`, no database                                             |
| `observability.metricsPath`                     | `/metrics` | Prometheus text format; never scraped by anything                    |
| `observability.readinessPath`                   | `/healthz` | Exists today; a real `SELECT 1`                                      |
| `metrics.serviceMonitor.enabled`                | `false`    | Needs the prometheus-operator CRDs                                   |
| `metrics.serviceMonitor.interval`               | `30s`      |                                                                      |
| `metrics.serviceMonitor.scrapeTimeout`          | `10s`      |                                                                      |
| `metrics.serviceMonitor.labels`                 | `{}`       | e.g. `release: kube-prometheus-stack`                                |
| `metrics.prometheusRule.enabled`                | `false`    |                                                                      |
| `metrics.prometheusRule.labels`                 | `{}`       |                                                                      |
| `metrics.prometheusRule.providerErrorRatio`     | `0.05`     | **Proposed, not measured**                                           |
| `metrics.prometheusRule.providerErrorWindow`    | `15m`      | **Proposed**                                                         |
| `metrics.prometheusRule.jobQueueBehindSeconds`  | `300`      | **Proposed**                                                         |
| `metrics.prometheusRule.alertEventWindow`       | `5m`       | **Proposed**                                                         |
| `metrics.prometheusRule.callbackEndpointWindow` | `3h`       | **Proposed**; `VpayCallbackEndpointUnconfirmed`, three hourly passes |

### Network

| Key                                                   | Default                     | Meaning                                                                                                                                     |
| ----------------------------------------------------- | --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| `service.type`                                        | `ClusterIP`                 |                                                                                                                                             |
| `service.port`                                        | `8080`                      |                                                                                                                                             |
| `service.annotations`                                 | `{}`                        |                                                                                                                                             |
| `ingress.enabled`                                     | `false`                     |                                                                                                                                             |
| `ingress.className`                                   | `nginx`                     | Step-6 decision (4)                                                                                                                         |
| `ingress.host`                                        | `""`                        | Required when enabled                                                                                                                       |
| `ingress.annotations`                                 | `{}`                        | Merged onto both Ingress objects                                                                                                            |
| `ingress.tls.enabled`                                 | `true`                      |                                                                                                                                             |
| `ingress.tls.clusterIssuer`                           | `letsencrypt-prod`          | cert-manager annotation                                                                                                                     |
| `ingress.tls.secretName`                              | `""`                        | Empty means `<fullname>-tls`                                                                                                                |
| `ingress.api.path` / `.pathType`                      | `/v1` / `Prefix`            |                                                                                                                                             |
| `ingress.api.limitRps` / `.limitBurstMultiplier`      | `20` / `3`                  |                                                                                                                                             |
| `ingress.token.path` / `.pathType`                    | `/v1/oauth/token` / `Exact` |                                                                                                                                             |
| `ingress.token.limitRps` / `.limitBurstMultiplier`    | `5` / `2`                   | Must be ≤ the api limit                                                                                                                     |
| `ingress.provider.enabled`                            | `true`                      | The rail callback's own Ingress. **On by default** — see below                                                                              |
| `ingress.provider.path` / `.pathType`                 | `/provider` / `Prefix`      | `/provider` is a literal owned by `vpay-api`; the guard refuses anything but it or `/`                                                      |
| `ingress.provider.limitRps` / `.limitBurstMultiplier` | `10` / `5`                  | Must be ≤ the api limit. Tighter on purpose: unauthenticated, and unlimited inside the process                                              |
| `ingress.provider.sourceRange`                        | `""`                        | `whitelist-source-range`, rendered only when set                                                                                            |
| `ingress.provider.servedElsewhere`                    | `""`                        | Required to set `enabled: false`                                                                                                            |
| `route.enabled`                                       | `false`                     | Gateway API instead of Ingress. Renders nothing without the Gateway API CRDs                                                                |
| `route.parentRefs`                                    | `[]`                        | Verbatim `ParentReference` list. Required when enabled — there is no `className` equivalent                                                 |
| `route.hostnames`                                     | `[]`                        | Empty falls back to `[ingress.host]`                                                                                                        |
| `route.annotations` / `.labels`                       | `{}`                        | Merged onto the rendered HTTPRoute                                                                                                          |
| `route.rateLimitedBy`                                 | `""`                        | Required unless the token rule carries an `ExtensionRef` filter. Rendered as the `vpay/rate-limited-by` annotation                          |
| `route.api.path` / `.pathType`                        | `/v1` / `PathPrefix`        | `PathPrefix`, not the Ingress spelling `Prefix`                                                                                             |
| `route.api.filters`                                   | `[]`                        | Verbatim `HTTPRouteFilter` list                                                                                                             |
| `route.token.path` / `.pathType`                      | `/v1/oauth/token` / `Exact` |                                                                                                                                             |
| `route.token.filters`                                 | `[]`                        | Where the rate-limit `ExtensionRef` goes                                                                                                    |
| `route.provider.enabled`                              | `true`                      | The rail callback, as a third rule on the same HTTPRoute                                                                                    |
| `route.provider.path` / `.pathType`                   | `/provider` / `PathPrefix`  |                                                                                                                                             |
| `route.provider.filters`                              | `[]`                        | Where a rate limit or source-IP `ExtensionRef` goes                                                                                         |
| `route.provider.servedElsewhere`                      | `""`                        | Required to set `enabled: false`                                                                                                            |
| `networkPolicy.enabled`                               | `false`                     | Off until you say where Postgres is                                                                                                         |
| `networkPolicy.ingressControllerNamespace`            | `ingress-nginx`             |                                                                                                                                             |
| `networkPolicy.monitoringNamespace`                   | `monitoring`                | The only source allowed to reach 9090                                                                                                       |
| `networkPolicy.dnsNamespace`                          | `kube-system`               |                                                                                                                                             |
| `networkPolicy.managementIngress.podSelector`         | `{}`                        | Pods in **this** namespace that may reach `/dash/v1`; required once `management.enabled` (see the guard)                                    |
| `networkPolicy.managementIngress.namespaceSelector`   | `{}`                        | A second, ORed peer: a whole namespace that may reach `/dash/v1`. Required once `route.enabled` publishes it                                |
| `networkPolicy.serviceIngress.peers`                  | `[]`                        | NetworkPolicy peers admitted to `-server` for `/svc/v1`, verbatim; a peer selecting everything is refused (`networkpolicy-service-ingress`) |
| `networkPolicy.database.cidrs`                        | `[]`                        | A managed instance's address                                                                                                                |
| `networkPolicy.database.namespace` / `.podSelector`   | `""` / `{}`                 | An in-cluster one                                                                                                                           |
| `networkPolicy.database.port`                         | `5432`                      |                                                                                                                                             |
| `networkPolicy.idpEgress.cidrs`                       | `[]`                        | Extra peers for the staff SSO IdP, `/dash/v1` pod only; none needed for a public IdP on 443, see "Egress to the staff identity provider"    |
| `networkPolicy.idpEgress.namespace` / `.podSelector`  | `""` / `{}`                 | An in-cluster IdP                                                                                                                           |
| `networkPolicy.idpEgress.port`                        | `443`                       |                                                                                                                                             |
| `networkPolicy.railsEgress.enabled`                   | `true`                      | Outbound HTTPS to the rails                                                                                                                 |
| `networkPolicy.railsEgress.port`                      | `443`                       |                                                                                                                                             |
| `networkPolicy.railsEgress.except`                    | RFC1918 + `169.254.0.0/16`  | Keeps the rule from reaching the VPC or the metadata endpoint                                                                               |
| `podDisruptionBudget.enabled`                         | `true`                      | Server only                                                                                                                                 |
| `podDisruptionBudget.minAvailable`                    | `1`                         | Integer, never a percentage                                                                                                                 |

### Misc

| Key                               | Default                                 | Meaning                                                                                                                                            |
| --------------------------------- | --------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| `serviceAccount.create`           | `true`                                  |                                                                                                                                                    |
| `serviceAccount.name`             | `""`                                    | Empty means the chart fullname                                                                                                                     |
| `serviceAccount.annotations`      | `{}`                                    |                                                                                                                                                    |
| `logFilter`                       | `info`                                  | `RUST_LOG`                                                                                                                                         |
| `logFormat`                       | `json`                                  | `VPAY_LOG_FORMAT` — already the binary's default                                                                                                   |
| `dashboard.enabled`               | `false`                                 | The admin frontend (ADR-0022): a Deployment and a Service                                                                                          |
| `dashboard.publicOrigin`          | `""`                                    | `VPAY_DASHBOARD_PUBLIC_ORIGIN`. **Required when `dashboard.enabled` is true** (the `dashboard-public-origin` guard)                                |
| `dashboard.clientId`              | `""`                                    | `VPAY_DASHBOARD_CLIENT_ID` = `dashboard_client.client_id`. Rendered only when set (VPA-5c)                                                         |
| `dashboard.redirectUri`           | `""`                                    | `VPAY_DASHBOARD_REDIRECT_URI`: one of `dashboard_client.redirect_uris`, byte for byte. Rendered only when set                                      |
| `dashboard.scope`                 | `""`                                    | `VPAY_DASHBOARD_SCOPE` = `dashboard_client.scope`. Rendered only when set                                                                          |
| `dashboard.ssoIssuer`             | `""`                                    | `VPAY_DASHBOARD_SSO_ISSUER` = `staff_auth.sso.issuer`. Optional; no SSO button without it. Rendered only when set                                  |
| `checkout.enabled`                | `false`                                 | vpay's own payment page. Off is a complete deployment — see below                                                                                  |
| `checkout.replicaCount`           | `2`                                     |                                                                                                                                                    |
| `checkout.port`                   | `3000`                                  | The Next.js standalone server's `PORT`; set as an env var so it cannot drift from the Service                                                      |
| `checkout.resources`              | `100m` / `128Mi` request, `512Mi` limit | **Placeholders**, as everywhere else here. The limit exists because an unbounded heap on a GC'd process evicts a node rather than restarting a pod |
| `checkout.apiUrl`                 | `""`                                    | This pod's view of vpay, for the server-side origins lookup. Empty renders this release's own server Service                                       |
| `checkout.publicApiUrl`           | `""`                                    | **Required when enabled.** A payer's browser's view of vpay; the app throws on a missing one                                                       |
| `checkout.service.type` / `.port` | `ClusterIP` / `3000`                    |                                                                                                                                                    |
| `checkout.ingress.enabled`        | `false`                                 |                                                                                                                                                    |
| `checkout.ingress.host`           | `""`                                    | Its own hostname — prefer this shape                                                                                                               |
| `checkout.ingress.path`           | `""`                                    | A prefix on `ingress.host`. Needs a `rewrite-target` annotation, and **nobody has run this shape**                                                 |
| `checkout.ingress.limitRps`       | `50`                                    | Looser than `/v1`'s on purpose: it is a page, not an authenticated write surface                                                                   |
| `checkout.route.enabled`          | `false`                                 | The page's HTTPRoute                                                                                                                               |
| `checkout.route.parentRefs`       | `[]`                                    | Empty means `route.parentRefs`                                                                                                                     |
| `checkout.route.hostnames`        | `[]`                                    | Its own hostname — prefer this shape                                                                                                               |
| `checkout.route.path`             | `""`                                    | A prefix on `route.hostnames`; the chart renders the `URLRewrite` that strips it. **Nobody has run this shape**                                    |
| `checkout.route.pathType`         | `PathPrefix`                            |                                                                                                                                                    |
| `checkout.route.filters`          | `[]`                                    | Appended after the `URLRewrite`, never before it                                                                                                   |
| `checkout.extraEnv`               | `[]`                                    | `PORT`, `HOSTNAME`, `VPAY_API_URL` and `NEXT_PUBLIC_VPAY_API_URL` are reserved (`extra-env-collision`)                                             |

## Why two Ingress objects

ingress-nginx applies `limit-rps` per Ingress object, so one object cannot
carry a tighter limit for `/v1/oauth/token` than for the rest of `/v1`. A token
request costs an RSA verification and a database write
(`oauth_client_assertion_jtis`); it is the expensive unauthenticated surface
and deserves the tighter limit. The `rate-limit-ordering` guard keeps the
tighter one tighter.

nginx enforces the limit **per controller replica**, so the effective global
limit is roughly `limitRps × controller replicas`. That is an approximation,
and naming it is the point — ADR-0009 assumes a rate limit exists, and until
now nothing in this repository checked that one was configured at all. An exact
global limit needs Gateway API's `BackendTrafficPolicy` and a rate-limit
service, i.e. a second component to operate — and the chart can now render the
Gateway API routing that policy would attach to, though not the policy itself.
See [Gateway API](#gateway-api).

## The rail callback

**`POST /provider/{code}/callback` is not under `/v1`, and until 2026-09-11 no
shape of this chart routed it.** That is a defect in the Ingress path this
chart has shipped since 2026-09-03, not something the Gateway API work
introduced; it is fixed on both mechanisms here because fixing one and not the
other would have left the new path carrying a bug it could have been born
without.

Three facts, none of which lives in the same crate as the others:

|                                                                                        | Where                                                                                               |
| -------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| The route is mounted at the **root**, beside `/v1` and not inside it                   | `vpay-api/src/provider_callback.rs` — `PROVIDER_NEST = "/provider"`, nested in `lib.rs`'s router    |
| The URL each rail is handed is `{deployment.public_base_url}/provider/{code}/callback` | `vpay_config::ProviderHost::effective_callback_url`, unless `providers[].callback_url` overrides it |
| This chart's `ingress.api.path` / `route.api.path` are `/v1`                           | `values.yaml`                                                                                       |

Nothing compiles those against each other. Together they mean a deployment
that enabled this chart's routing and nothing else answered **every MTN MoMo
and Orange Money callback with the ingress controller's 404** — vpay never
received the request, wrote no log line, and settlement degraded to the poll
ladder while every object reported healthy. `docs/reference/rails.md` already
records that the callback **path** is the half that drifts silently, "because
the route lives in `vpay-api` and the derivation in `vpay-config`, and neither
crate compiles against the other".

So `ingress.provider` and `route.provider` are **on by default**: a rail
callback is not optional for any deployment that takes money. On the Ingress
side it is a **fourth object**, not a third path on the API's, for the same
reason the token endpoint is a second — ingress-nginx applies both `limit-rps`
and `whitelist-source-range` per Ingress object, and this surface wants its own
value for each. On the Gateway API side it is a third **rule**, because filters
there are per-rule.

**Its rate limit is tighter than `/v1`'s (10 vs 20), and the
`rate-limit-ordering` guard keeps it no looser.** `/provider` takes no bearer
token and `/v1` does; more to the point, `provider_callback.rs`'s own header
says of the route that "nothing else here is a rate limit: **there is none**".
A caller who knows a live charge's v4 `provider_reference_id` can hold that
charge at roughly one authenticated rail request per worker claim, because the
pull-forward floor is ten seconds while the poll ladder's rungs grow. The edge
limit is the only one that exists for this surface, which is not true of `/v1`.
The number itself is proposed, like every number in this chart. The body cap is
`16k`, matching the handler's own `CALLBACK_BODY_LIMIT_BYTES` rather than
`/v1`'s 64k.

**Turning it off is defensible and has to be said out loud.** A rail can be
pointed at a callback host of the deployment's choosing through
`providers[].callback_url` (MTN's must be on the domain registered as the API
user's `providerCallbackHost`), so an operator may legitimately terminate
callbacks somewhere this chart does not render. _(This said "MTN additionally
allows an IP-allowlisted callback host of its own" until 2026-10-22; no MTN
page read says so — RFC-0013 § 11, item 5.)_ The `provider-callback-routable` guard therefore makes it **opt-out,
not opt-in**: `enabled: false` needs one line in `servedElsewhere` naming what
serves the prefix instead — the same mechanism, and the same reasoning, as
`route.rateLimitedBy`.

That guard has one arm the others do not, and it is the only place in this
chart that reads `config.overlay` as anything but an opaque string: when the
overlay is present and parses, it lists `providers[]`, so a `servedElsewhere`
sentence while an **enabled** provider carries no `callback_url` override is a
claim contradicted by the configuration this same release mounts. Absent,
unparseable, or listing no providers, that arm says nothing and the
requirement for a sentence still stands. A third arm refuses a `path` that is
neither `/provider` nor `/`: the literal belongs to `vpay-api`, and this chart
does not get to rename it.

## Gateway API

`route.enabled: true` renders `HTTPRoute`s instead of `Ingress`es, for a
cluster that runs a Gateway (Traefik, Envoy Gateway, Istio, Cilium) rather than
ingress-nginx. It was added 2026-09-11 because until then this chart could
express routing in exactly one way: a Gateway API cluster had to hand-write its
own HTTPRoutes outside the chart and keep their paths in step with
`ingress.api.path` / `ingress.token.path` by hand — a duplicated list of things
that move together, which is the defect this repository's own conventions name.

It is an **alternative** to `ingress:`, not a migration of it. Enabling one does
not disable the other; a cluster that turns on both gets two controllers
answering for the same hostname, and that is an operator's decision rather than
the chart's. Both templates are guarded by
`.Capabilities.APIVersions.Has "gateway.networking.k8s.io/v1"`, so a cluster
without the Gateway API CRDs renders nothing rather than failing at install.

```yaml
ingress:
  enabled: false
route:
  enabled: true
  parentRefs:
    - name: traefik-gateway
      namespace: traefik
      sectionName: websecure
  hostnames: [api.vpay.example]
  token:
    filters:
      - type: ExtensionRef
        extensionRef: { group: traefik.io, kind: Middleware, name: vpay-token-ratelimit }
```

**One HTTPRoute, two rules — where the Ingress path needs two objects.** The
split exists because ingress-nginx applies `limit-rps` per Ingress _object_.
Gateway API attaches filters per _rule_, so one object carries both, and
precedence between them is the specification's rather than a controller's: an
`Exact` match is ordered ahead of a `PathPrefix` one, so `/v1/oauth/token` takes
the token rule and the rest of `/v1` takes the api rule. The
`rate-limit-ordering` guard has no counterpart here — there are no two numbers
to invert.

**Four things the Ingress path does that this one does not**, because Gateway
API has no portable spelling for any of them:

|                  | Ingress                                                  | Gateway API                                                                                                                                                                          |
| ---------------- | -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| rate limit       | `nginx.ingress.kubernetes.io/limit-rps`                  | nothing portable — see below                                                                                                                                                         |
| request body cap | `proxy-body-size: 64k`                                   | a listener/implementation setting on the Gateway                                                                                                                                     |
| HTTP → HTTPS     | `ssl-redirect`                                           | a second HTTPRoute on the `:80` listener with a `RequestRedirect` filter — **not rendered**, because the chart would have to guess the listener and a wrong guess is a redirect loop |
| TLS              | the Ingress names its Secret and its cert-manager issuer | the **listener's** `certificateRefs`. `ingress.tls` has no equivalent here and is not consulted                                                                                      |

**The rate limit is the one the chart refuses to drop in silence.** ADR-0009
assumes a limit in front of `/v1/oauth/token`. Gateway API has no core filter
and no standard-channel policy for one: every implementation does it with its
own object, reached through an `ExtensionRef` filter (Traefik: a `traefik.io`
`Middleware`; Envoy Gateway: a `BackendTrafficPolicy`). A chart that guessed at
one would be wrong on every other controller, and a chart that quietly emitted
none would drop the assumption with no symptom but an unmetered token endpoint.

So the `route-rate-limit` guard insists on one of two things, and fails the
render without either:

1. **an `ExtensionRef` filter on `route.token.filters`** — your controller's own
   rate-limit object, whatever it is. Preferred.
2. **`route.rateLimitedBy`**, one line naming what enforces it somewhere this
   chart cannot see (a CDN, a WAF, a policy attached to the Gateway listener).
   It is rendered onto the HTTPRoute as the `vpay/rate-limited-by` annotation,
   so the claim lives in the cluster and `just helm-check` can grep for it the
   same way it greps the Ingress for `limit-rps`.

Free text, deliberately, and not a boolean: a boolean is a box to tick, and
"ADR-0009's assumption still holds" should not be assertable by typing `true`.
The chart cannot check that either spelling is _true_. What it refuses is
silence.

**The checkout page's path-prefix shape is the one place Gateway API is
strictly better here.** The app is not `basePath`-aware, so a prefix has to be
rewritten away; the Ingress shape leaves that to a controller-specific
`rewrite-target` annotation the operator supplies, while `checkout.route.path`
renders a `URLRewrite` filter with `ReplacePrefixMatch: /`, which is in the
specification. It is still _extended_ support rather than core — an
implementation may decline it — and, like the Ingress shape it improves on,
**nobody has run it**.

## Verifying the chart

```bash
just helm-check
```

which is exactly what CI's `deploy` job runs. It:

1. `helm lint`s the chart with the defaults, with `ci/values-full.yaml`, with
   `ci/values-route.yaml` and with `ci/values-route-networkpolicy.yaml`;
2. `helm template`s all four — the two route ones need `--api-versions`,
   see (5);
3. renders every file under `ci/guards/`, requiring each to **fail** with its
   own guard name in the message;
4. greps the rendered Ingress for `nginx.ingress.kubernetes.io/limit-rps` and
   checks the token limit is the tighter of the two, then renders the rail
   callback's own Ingress and checks it carries a `/provider` path and a
   `limit-rps` no looser than `/v1`'s;
5. renders `ci/values-route.yaml` with
   `--api-versions gateway.networking.k8s.io/v1` and checks the rendered
   HTTPRoute either carries an `ExtensionRef` filter on the token rule or
   declares `vpay/rate-limited-by` and carries a `/provider` rule, then renders
   the same file **without** the flag and checks no `HTTPRoute` appears at all
   — the `.Capabilities` gate, asserted rather than assumed;
6. renders `ci/values-route-networkpolicy.yaml` — the only values file that
   produces the `/dash/v1` HTTPRoute rule **and** the `-management`
   NetworkPolicy — and checks the two agree: the path is published and the
   policy admits the namespace the Gateway in `route.parentRefs` runs in.
   The `networkpolicy-management-route` guard refuses the incoherent
   combination; a `fail` guard cannot assert the coherent one, so it is
   asserted here over the rendered YAML, the way the checkout page's two
   directions already are;
7. builds `deploy/helm/fixtures/wrapper` — a parent chart that depends on this
   one and sets `global` — then lints and renders it, and checks three things:
   it renders, the objects are exactly the default render's (`global` is
   accepted, not read), and an unknown key under `vpay:` is still refused by
   the schema. See [As a dependency of another chart](#as-a-dependency-of-another-chart);
8. runs `kubeconform -strict -summary` over all four renders, with
   `-schema-location default` for built-in kinds and the
   [datreeio/CRDs-catalog](https://github.com/datreeio/CRDs-catalog) location
   for `ServiceMonitor` and `PrometheusRule`.

It is **not** part of `just ci`: kubeconform downloads its schemas, and
`just ci` is expected to work offline. Run it by hand when you touch the
chart; CI runs it on every pull request either way.

---

## Status

Written 2026-09-03, step 6 block B.

### What has actually been verified

- `helm lint` passes on the defaults and on `ci/values-full.yaml`.
- `helm template` renders 6 objects with the defaults and 14 with
  `ci/values-full.yaml`.
- All **25** guards fire on their own values file, each with its own name in
  the message, and `just helm-check` also checks that the twenty-five names it
  expects are exactly the twenty-five guard names on disk — so deleting a guard _and_
  its values file fails rather than passing quietly. (**This said "15" until
  2026-09-10** and had been wrong since the sixteenth landed; `worker-concurrency-pool`
  made it nineteen, `route-attachment` + `route-rate-limit` made it twenty-one,
  and `provider-callback-routable` made it twenty-two; ADR-0022 swapped
  `dashboard-not-templated` for `connection-budget` (still twenty-two) and the
  review pass added `networkpolicy-management-ingress`, which makes it
  twenty-three. **CORRECTED 2026-09-16**, on the second review: this sentence
  then said "All **22** guards fire" in the same breath as "twenty-three names
  … twenty-three files", so it was internally contradictory for one day. The
  remediation added `networkpolicy-management-route`, which makes it
  twenty-four. Measured:
  `25 fixtures, 24 guards, all fired by name (24 expected)` — twenty-five
  because `connection-budget` has two fixtures, one per direction. **2026-10-26**: `envelope-keys-secret` (VP-3) is the twenty-fifth guard and, like `connection-budget`, has a fixture per direction, so the count to expect is `27 fixtures, 25 guards, all fired by name (25 expected)`; `helm` was not available where it was added, so that line is derived, not measured.) Proven negatively too, which is the
  only thing that says these are checks rather than decoration: disabling the
  `grace-period` and `rate-limit-ordering` guards makes `just helm-check`
  fail, and so — verified in the Step 6 review pass, by neutering each `fail`
  in `templates/_validate.tpl` and re-running — does disabling either of the
  two guards that pass added, `rails-egress-except` and
  `extra-env-collision`. In each case the recipe reported that the guard
  "did not fire" and named it.
- `kubeconform -strict` validates 20 rendered resources across both files —
  17 built-in and 3 Prometheus CRDs — with 0 invalid and 0 skipped.
- Removing the `limit-rps` annotation from the Ingress template makes
  `just helm-check` fail.

**Added 2026-09-11, the Gateway API path** (`route:` and `checkout.route:`):

- `helm lint` passes on `ci/values-route.yaml` too, and `just helm-check` now
  lints and renders three value sets rather than two.
- The two new guards, `route-attachment` and `route-rate-limit`, fire on their
  own values files by name, and — with `provider-callback-routable`, below —
  the expected set in `just helm-check` is twenty-three rather than nineteen.
- Proven negatively, the same way the earlier guards were: neutering the
  `route-rate-limit` `fail` in `templates/_validate.tpl` makes `just
helm-check` report that the guard "did not fire" and name it. See the
  "httproute rate limit" step for the other half — it asserts the _rendered_
  YAML carries either the `ExtensionRef` filter or the annotation, so a
  template that stopped emitting one would fail even with the guard intact.
- `kubeconform -strict` validates the rendered `HTTPRoute`s against the
  upstream `gateway.networking.k8s.io/v1` schema from the CRDs catalog —
  35 resources across the three renders, 0 invalid, **0 skipped** (a skipped
  one would mean the schema was never found and nothing was checked).
- The `.Capabilities.APIVersions.Has` gate is asserted, not assumed: the same
  values file rendered without `--api-versions gateway.networking.k8s.io/v1`
  produces no `HTTPRoute` and no error.
- **The Ingress path gains exactly one object and changes nothing else.** It is
  NOT byte-identical, and an earlier draft of this section claimed it was —
  that claim was true of the Gateway API work alone and stopped being true when
  the rail callback fix landed in the same change. Measured against the parent
  commit (`6b1b7d8`), rendered from a throwaway worktree:
  - `helm template` with the **defaults** (`ingress.enabled: false`) is
    byte-identical — the new object is behind the same switch as the old ones.
  - `helm template --set ingress.enabled=true --set ingress.host=…` differs by
    **one added document and nothing else**: the `<release>-provider` Ingress.
    Stripping that document from the new render makes the two files `diff`
    clean, so `<release>-api` and `<release>-token` are byte-for-byte what they
    were.
  - `ci/values-full.yaml` differs the same way: one added `Ingress`,
    `vpay-provider`, and no other line.

  **A `helm upgrade` of an existing release therefore creates one new Ingress
  object it did not have.** That is the fix, not a side effect — before it, the
  release was dropping every rail callback — but it is a change to a shipped
  path and an operator who has a hand-written `/provider` Ingress of their own
  should set `ingress.provider.enabled: false` with a `servedElsewhere`
  sentence before upgrading, or the two objects will both claim the prefix.

### What has NOT been verified — most of it

- **`networkPolicy.idpEgress` (restored 2026-10-30, VPA-4) has never run in a
  cluster, nor against a real identity provider.** It is the rule #383 deleted,
  put back as it stood. `just helm-check` passes with it (Helm 3.19.0,
  kubeconform: 68 resources valid), with `ci/values-full.yaml` setting both of
  its shapes on the `-management` policy. Not checked: that the CNI enforces it,
  and the `-server`-tier branch of `vpay.idpEgressRules` (management off):
  every CI values file that turns `networkPolicy` on also turns `management` on,
  so `just helm-check` never renders that branch (rendered by hand once, with
  the rule on `-server` and on neither the worker nor the split `-server`).
- **No cluster has ever run this.** Not a real one, not kind, not minikube.
  Step-6 decision (9) put a kind smoke test out of scope for this step, so
  nothing here says anything about scheduling, admission, or whether these
  objects can coexist.
- ~~**The liveness probes point at a listener that does not exist.**~~
  **Corrected 2026-09-03, same day.** Block A landed `--observability-bind`,
  `/livez` and the worker's first HTTP listener; both Deployments' own
  `tests/cli.rs` drive the running process and assert that `/livez` and
  `/metrics` answer on that port and 404 on the traffic port. Struck through
  rather than deleted because this chart was written against the earlier
  state and a reader comparing the two should see the gap close rather than
  wonder whether it was ever real. What remains true: an image older than
  that listener has nothing on port 9090, and the kubelet will restart both
  pods in a loop against one — pin `images.*.digest`.
- ~~**Every PrometheusRule query names a metric no build emits.**~~
  **Corrected 2026-09-03, same day:** block C landed the instrumentation, so
  `vpay_provider_requests_total`, `vpay_charge_transitions_total`,
  `vpay_jobs_*` and `vpay_alert_events_total` are all recorded and served on
  `--observability-bind`. **What has never happened is a scrape.** No
  Prometheus has polled a vpay process, so no rule here has ever been
  evaluated against a real series — it has never fired, never failed to fire,
  and never been tested against real data. `metrics.prometheusRule.enabled`
  and `metrics.serviceMonitor.enabled` are both `false` by default.
- **`VpayProviderErrorRateHigh` will fire on ordinary declines.** Its
  numerator is `error_kind!=""` — every failed port call, which is what makes
  it able to fire during a rail outage (`provider_unavailable`) at all — and
  that set includes `charge_declined`, a rail _decision_ rather than a rail
  failure. Whether to exclude declines is a maintainer decision to make with
  the threshold itself; see `docs/runbooks/provider-error-rate.md`.
- **Every alert threshold is proposed, not derived.** Step-6 decision (5): the
  runbooks contained no numbers to transcribe. Each rule carries
  `provisional: "true"`.
- `readOnlyRootFilesystem: true` is "no observed writer", not "proven". The
  `scratch` image has no writable path and nothing in either binary opens a
  file for writing, but no pod has run to confirm it.
- `signingKey.defaultMode: 0440` is reasoned from Kubernetes' documented
  ownership rule for `fsGroup`ed Secret volumes, not observed.
- The NetworkPolicy has never been enforced by a CNI. A cluster whose CNI
  ignores NetworkPolicy and one that honours it look identical from here.
- The PodDisruptionBudget's behaviour during a rolling restart or a node drain
  is untested.
- **Nothing has verified that ingress-nginx honours `limit-rps` at all.** CI
  checks that the annotation is _present in the rendered YAML_. That is the
  whole claim.
- No Gateway has ever accepted one of these HTTPRoutes.** Not a Traefik one,
  not an Envoy Gateway one, not any. Nothing has checked that a `parentRef`
  resolves, that a Gateway's `allowedRoutes` admits a route from this
  namespace, that the `Exact`-before-`PathPrefix` precedence the two rules rely
  on behaves as specified in a real implementation, or that the `URLRewrite`
  filter on the checkout page's path shape is supported by anything. The claim
  is the same one the Ingress path makes: it renders, and it validates against
  the published schema.
- `route.rateLimitedBy` is an assertion by a human, checked by nobody.** The
  `route-rate-limit` guard refuses an empty one; it cannot tell a true sentence
  from a false one, and neither can CI. The `ExtensionRef` spelling is no
  better off — the chart renders the reference and never looks for the object
  it names, so a typo'd `Middleware` name is an unmetered token endpoint that
  renders, validates and reports healthy.
- The resource requests and limits are placeholders. No profiling exists.
- The images the chart references have never been pulled from GHCR by this
- The resource requests and limits are placeholders. No profiling exists.
- The images the chart references have never been pulled from GHCR by this
  chart; ~~publishing them is block A.~~ **Updated 2026-09-05: publishing has
  happened** — release run `33929374661` (2026-09-04) pushed and signed all
  four. The unproven half is the pull, not the push: nobody has pulled one,
  and GHCR package visibility could not be measured (no `read:packages` scope;
  anonymous pull refused).
- **`publish-chart` has now executed its steps, and failed (2026-09-20).**
  This is a separate claim from the images bullet above — that one is about
  the images the chart _references_, this one is about the chart _artifact_.
  Run `35491807158` (tag `v0.2.2`) is the job's first real execution:
  thirteen other jobs went green and `publish-chart` went red, at
  `cosign sign`, with `UNAUTHORIZED: unauthenticated: User cannot be
authenticated with the token provided` — after the chart had already been
  pushed. Measured against the registry that day: `ghcr.io/vaam-apps/charts/vpay`
  carried exactly one tag, `0.2.1`; its `.sig` manifest answered HTTP 404
  (unsigned); an anonymous manifest pull answered HTTP 200. **That last point
  corrected the claim two bullets below used to make**, that the first push
  creates a private package needing a human — it did not; the package was
  public. `charts/vpay:0.2.1` was also mislabelled: it was published while
  `Chart.yaml`'s `version:` was `0.2.1` and `appVersion` had already moved to
  `0.2.2`, so it defaulted `images.*.tag` to a release it did not match. The
  republish guard could never have repaired it in place — see
  [Install](#install) — so the maintainer deleted that package version from
  GHCR outright on 2026-09-20, the same day.
- **`publish-chart` has since executed its steps and succeeded (2026-09-20).**
  Tag `v0.3.0`, run `35492982589` (`chore: release master`): all fourteen
  jobs green, including `publish-chart` — the chart packaged, pushed, and
  signed. This is the first end-to-end success of the chart path, and #223's
  second registry login (below) is what made signing work this time.
  `charts/vpay:0.2.1` was deleted from GHCR later the same day, once `0.3.0`
  had published and signed cleanly; `0.3.0` and its signature are the only
  chart artifacts left in the registry.
- **The push-then-sign guard could not resume, and that stranded the
  `v0.2.2` release.** Before this branch it had three outcomes and stopped on
  "already published," so a re-run of `v0.2.2` would have seen the chart that
  same run had just pushed and refused before it could ever sign it —
  push-then-sign is not atomic, and a guard that cannot tell "somebody
  already released this" from "this job died halfway through releasing it"
  turns any signing failure into a release the pipeline cannot finish. This
  branch gives it a fourth outcome: published with no signature found now
  means resume (skip the push, sign the existing digest) rather than fail.
  **The "published AND signed" branch is no longer untested** — checked
  against the real registry now that `0.3.0` is signed, it correctly reports
  a collision and refuses to re-push. **The resume branch itself — skip the
  push, sign the digest already there — has still never run.** `v0.3.0` took
  the "not found → push" branch: it was a clean first-time publish, not a
  release stranded between push and sign, so nothing has yet exercised the
  actual resume. See
  [docs/runbooks/release.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/runbooks/release.md) §8.
- Nobody has installed this chart from the registry, and no cluster has ever
  run one that was (that was already true of the local-checkout path too, and
  stays true either way).
- GHCR package visibility for the chart is no longer unmeasured: see the
  first bullet above — the package is public, confirmed by an anonymous pull
  against the tags that have been pushed.

### Follow-ups

- A kind smoke test — it needs a real Postgres and the signing-key Secret,
  i.e. a second copy of the e2e job, for the ability to catch scheduling
  errors. Deferred by decision (9), worth doing.
- `helm unittest` for the object shapes, rather than kubeconform alone.
- A dashboard (and checkout) pod actually started under `runAsNonRoot: true`
  from an image carrying the numeric `USER 1000:1000` — the previous images
  (named `USER node`) were refused by the kubelet on 2026-10-18, so no pod of
  either has run yet.
- A cluster run of the checkout page's path-prefix Ingress shape, which is
  templated and unexercised. Its Gateway API twin — `checkout.route.path` and
  the `URLRewrite` filter — is in exactly the same position.
- A cluster run of the Gateway API path at all, on any implementation, and a
  rendered example of the rate-limit object `route.token.filters` is meant to
  reference. The chart names `traefik.io`/`Middleware` in a comment and
  templates nothing; whether it should is an open question, not an omission.
- An HPA, once anything has measured what would drive it.

## `/svc/v1` and the split release

`/svc/v1` (the door the service that pairs console keys, vaam, walks through;
ADR-0036) is on the **business** surface, so a split release serves it from
`-server`, behind the `vpay` Service: vaam keeps the one in-cluster origin it
already dials (`http://vpay:8080`) and `-management` still admits the dashboard
alone. Three consequences, each asserted by `just helm-check`:

- the default-deny policy on `-server` admits only the ingress controller, so
  the caller must be listed in `networkPolicy.serviceIngress.peers`
  (`namespaceSelector` and `podSelector` in one peer for a caller in another
  namespace);
- the `-management` policy does **not** admit that caller;
- no HTTPRoute or Ingress carries `/svc`: a service reaches it inside the
  cluster and nothing public has a use for it.

Nothing is mounted without a `dashboard:` block in the overlay
(`config.overlay`): with none the release has no console, and both `/dash/v1`
and `/svc/v1` answer `404`.
