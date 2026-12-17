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
[Status](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/deploy/helm/vpay/README.md#status).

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
anyone has read. Read [Status](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/deploy/helm/vpay/README.md#status) before you rely on any of this.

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
by `file://` path and sets `global`; `cargo xtask helm-check` lints and renders it. The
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

## More

Every value is in [values.yaml](values.yaml), and
[values.schema.json](values.schema.json) refuses a value it does not know. The
guide for people is at [vpay-oss.vaam.store](https://vpay-oss.vaam.store).
