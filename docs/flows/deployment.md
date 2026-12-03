# Deployment

How a vpay build becomes a running deployment: what an image contains, what
must exist around it before it can start, what order things happen in at boot,
and what stops a bad configuration before it becomes an outage.

> This document describes the **Kubernetes** deployment shape introduced in
> Step 6. `compose.yml` / `compose.e2e.yml` / `compose.demo.yml` remain the
> local and CI shape and are unchanged by it. See the Status section at the
> end for what is actually built — the short version is that the chart renders
> and has never run.

## 1. What ships

**Three** images since 2026-09-07, published to
`ghcr.io/vaam-apps/vpay-{server,dashboard,checkout}` (step-6 decision (1),
extended by Step 9, reduced by issue #77).

| Image            | Base             | Contents                                                                                   |
| ---------------- | ---------------- | ------------------------------------------------------------------------------------------ |
| `vpay-server`    | `scratch`        | one static musl binary, plus `config/` baked at `/config`. Runs **both** backend workloads |
| `vpay-dashboard` | `node:24-alpine` | the Next standalone server                                                                 |
| `vpay-checkout`  | `node:24-alpine` | vpay's own hosted/embedded payment page                                                    |

### `ghcr.io/vaam-apps/vpay-worker` is retired, as of 2026-09-07

There was a fourth image. `backends/Dockerfile` had a second `FROM scratch AS
worker` stage holding a second binary, `release.yml` built it on two runners,
merged a manifest list for it and signed it, and the chart had an
`images.worker` block to pin it. All of that is gone with issue #77: the two
binaries were always one `cargo` invocation over one dependency graph, so the
second image bought a second pull and a second signature for the same code.

What runs the worker now is **this** image with `worker` as its argument —
`command: ["worker"]` in compose (compose's `command:` is the Docker CMD, and
the image's `ENTRYPOINT` is `["/vpay-server"]`), `args: ["worker"]` in the
chart (Kubernetes `args` is the CMD; its `command` would _replace_ the
entrypoint, so the chart must not use it and does not).

What an operator has to do about it:

- **A values file that sets `images.worker` now fails `helm lint`** rather
  than being ignored — `values.schema.json` is `additionalProperties: false`
  and the key was removed, deliberately, so that a pinned-but-unused digest
  cannot sit in a values file looking load-bearing.
- **The GHCR package still exists** and is frozen at the last `:edge` and
  `sha-<40 hex>` `release.yml` pushed to it (the digest recorded in that
  workflow's header, `sha256:08667b03…`, from run `33929374661` on
  2026-09-04). Nothing publishes to it any more.

  > **Maintainer action, open since 2026-09-07 — delete or archive
  > `ghcr.io/vaam-apps/vpay-worker`.** It has _not_ been deleted and nobody
  > has checked whether it can be: deleting a GHCR package needs a
  > `delete:packages` scope this repository has never held, the same 403 the
  > "GHCR visibility was attempted and could not be measured" note in the
  > Status section below records. It is left rather than half-attempted, and
  > it is written here as a task with an owner rather than as a fact,
  > because the failure mode is specific: a package nothing publishes to
  > still answers a `docker pull`, so a deployment that has not been
  > upgraded keeps silently running 2026-09-04's worker binary against a
  > newer server image and a newer schema. Whoever holds the token decides
  > between deleting it, marking it deprecated, or leaving it and accepting
  > that. Nothing in this repository can make that call.

- **A cluster running the old two-image release keeps working**; nothing
  removes an already-pulled image. The next `helm upgrade` moves the worker
  Deployment onto the server image.

**`ghcr.io/vaam-apps/vpay-checkout`** — vpay's own hosted/embedded payment
page (`frontends/apps/checkout`), built from `frontends/Dockerfile`'s
`checkout` target. A second Next.js image beside the dashboard's, and the
first one this repository deploys: the chart templates it under
`checkout.enabled` (default false). It runs as the `node` user, declared as the numeric `USER 1000:1000` (a
named `USER node` is refused by the kubelet under `runAsNonRoot`; corrected
2026-10-18), with a
read-only root filesystem and a memory-backed `emptyDir` on `/tmp`, holds no
merchant credential, no rail credential and no signing key, and reads no
YAML — its whole configuration is two environment variables. Published and
signed by `release.yml` exactly as the other three are, and like them it has
never actually been published.

### The checkout page is a second deployable, and it needs two API URLs

`checkout.apiUrl` is **this pod's** view of vpay — `middleware.ts` calls
`GET {apiUrl}/v1/browser/checkout/origins?key=…` server-side to build the
embedded page's `Content-Security-Policy: frame-ancestors`. Empty means this
release's own server Service, which is right in-cluster. Missing entirely is
not an error: the embedded page's CSP becomes `frame-ancestors 'none'` —
correct, fail-closed, and it means no merchant can embed.

`checkout.publicApiUrl` is **a payer's browser's** view: the `/v1/browser`
origin every confirm and poll goes to. It is required when the page is
enabled, enforced by a named guard rather than defaulted, because the app
throws on a missing `NEXT_PUBLIC_VPAY_API_URL` and a default would be a pod
that starts, fails readiness and never says why.

A third value lives outside the chart and must agree with the page's
Ingress: **`checkout.public_base_url` in vpay's own profile overlay**, which
is the origin every payer link vpay mints is built on. The chart cannot
check it — the overlay is opaque YAML to it — and a disagreement is a
`session.url` that resolves to nothing, with no log anywhere naming a port.

The **backend** image has no shell, no package manager and no writable
path ([ADR-0004](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0004-musl-mimalloc.md)). Three consequences follow
from that and they show up everywhere below:

- there is no `HEALTHCHECK` and no `kubectl exec` debugging — everything is
  observed from outside the container;
- the deployment configuration is _baked in_, so a config change is a rebuild
  or an overlay mount, never an edit in place ([ADR-0003](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0003-yaml-configuration.md));
- `USER 65532:65532` is a raw UID, because `scratch` has no `/etc/passwd`.

## 2. Images: how they are published, tagged and signed

`.github/workflows/release.yml` is the only thing in this repository that
pushes an image; `ci.yml` builds both backend images for the e2e stack and
throws them away.

| Trigger              | Tags applied to every image    |
| -------------------- | ------------------------------ |
| `push` of a `v*` tag | `1.2.3`, `1.2`, `sha-<40 hex>` |
| `push` to `master`   | `edge`, `sha-<40 hex>`         |

No `latest`, deliberately: a real deployment pins a digest (§8), and a floating
`latest` invites the one deployment shape this documentation argues against.

**Both architectures are built natively.** amd64 on `ubuntu-latest`, arm64 on
`ubuntu-24.04-arm` (step-6 decision (8)) — one job per (image, architecture),
each pushing an untagged manifest **by digest**, and a `merge` job assembling
the manifest list with `docker buildx imagetools create` and applying the tags
above once. The reason is `backends/Dockerfile`: it compiles the _builder's own
host triple_, read from `rustc -vV`, so it is never a cross-compile. QEMU would
preserve that too, and pay for `ring`'s asm and mimalloc's C build emulated.
[ADR-0014](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0014-builder-host-musl-triple.md) records the consequence for
`.cargo/config.toml`: `-C target-feature=+crt-static` is now stated for
`aarch64-unknown-linux-musl` as well as `x86_64-unknown-linux-musl`, so the two
images are static for the same stated reason rather than one of them relying on
a compiler default.

Both Dockerfiles are built from the **repository root** (`context: .`), the
same context `compose.e2e.yml` uses, because `backends/Dockerfile` copies
`sdks/rust` and `examples/merchant-demo` — cargo refuses to load a workspace
whose `members` list names a missing directory.

One `--build-arg` is passed: **`VPAY_GIT_SHA=${{ github.sha }}`**, which
`backends/Dockerfile` re-exports as an `ENV` into the builder stage (an `ARG`
alone is invisible to rustc) and which surfaces at runtime as
`vpay_build_info{git_sha="…"}` on `/metrics`. Its default is `unknown`, and
that is the value every build outside this workflow gets — `just
release-dry-run` deliberately passes nothing, because a dry run's images are
never pushed and stamping one with a real commit would advertise an artefact
nobody can pull. Nothing ever runs `git rev-parse`: the build context is a
`COPY` of source trees with no `.git` in it, so a sha obtained that way would
describe the build machine's checkout rather than the image.

Each image carries `provenance: mode=max` and an SBOM, both written into the
image index by buildx. For a `FROM scratch` image with no shell to inspect it
with, those are the only description of what is inside.

**Signing is keyless** (step-6 decision (3)). `cosign sign --yes <image>@<index
digest>` runs with the workflow's GitHub OIDC token; there is no key to store
or rotate, and verification names the workflow instead:

```bash
cosign verify \
  --certificate-identity-regexp '^https://github\.com/vaam-apps/vpay/\.github/workflows/release\.yml@refs/(tags/v.*|heads/master)$' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  ghcr.io/vaam-apps/vpay-server:1.2.3
```

Two limits worth knowing before you build a policy on it: only the **manifest
list** digest is signed, not the per-architecture children, so pinning a child
manifest's digest is outside the signature; and renaming `release.yml` **or
the GitHub organisation** changes the certificate identity and breaks every
downstream `cosign verify` — the identity is the full workflow URL,
`https://github.com/<owner>/vpay/...`, and it is fixed at signing time. The
regexp above already reflects the organisation's 2026-09-04 rename
(`vaam-store` -> `vaam-apps`); verifying a signature made before that date
needs the old owner in the regexp instead.

`just release-dry-run` rehearses what can be rehearsed locally — the three
builds for the host architecture, then `just helm-check`. It rehearses neither
the registry, nor the attestations, nor the signature, nor the other
architecture. [../runbooks/release.md](../runbooks/release.md) is the procedure.

## 2a. The chart itself: how it is published and signed

The chart is a fourth artifact, published to the same registry as the images
and by the same workflow, but on its own path: `release.yml`'s
`publish-chart` job pushes `deploy/helm/vpay` to
`oci://ghcr.io/vaam-apps/charts/vpay` — an OCI artifact, not a second
hosting mechanism, since Helm has needed no separate chart-repository format
since 3.8.

**Tags only**, which is the one place this job does not mirror §2. An OCI
chart's tag is not a label a workflow step chooses; `helm push` reads it
straight from `Chart.yaml`'s own `version:`, and there is no second name a
`type=raw,value=edge` step could move independently of it. An `edge` chart
would therefore mean either republishing one version over itself on every
push to `master`, or inventing accumulating pre-release version strings that
`helm search` would then happily offer as real. Between releases the chart
stays what it has always been — a directory in a clone, installed with `helm
upgrade --install vpay deploy/helm/vpay`, which `deploy/helm/vpay/README.md`
has always described and which `just helm-check` exercises on every PR — so
the job only runs `if: startsWith(github.ref, 'refs/tags/v')`.

**`needs: [namespace, merge]`**, and specifically the images' `merge` job
rather than the per-architecture builds: the chart's `values.yaml` defaults
`images.*.tag` to `.Chart.AppVersion`, so a chart published before the three
images it names exist would resolve to tags GHCR does not have yet. The
chart cannot come before the thing it points at.

**The version checks.** `appVersion` must equal the tag, and since
2026-09-20 so must `version:` — release-please owns that line now and the job
asserts all three agree. It did not always: `version:` was hand-bumped until
`v0.2.2` published a chart numbered **0.2.1**, because `appVersion` moved and
nothing moved `version:`. AGENTS.md § Releasing records that change and its
cost, which is that the chart can no longer be released independently of the
application.

**The republish guard, and why it has four answers rather than two.**
`helm push` to an OCI registry overwrites an existing tag silently — no
error, no warning, exit 0 either way. Before pushing, the job asks
`helm show chart oci://ghcr.io/vaam-apps/charts/vpay --version <chart
version>`.

The obvious reading of a hit is "already released, stop". That was the
original design and it was wrong, because **push-then-sign is not atomic**.
In the job's first real run the push succeeded and the signature did not, and
the guard then refused every re-run — it saw the chart that same run had
pushed. The release could not be finished by the pipeline that started it.

So a hit is now split by whether a **signature** exists. Published and signed
is a real collision and stops the release. Published and unsigned means a
previous run died in the gap, and the job resumes: it skips the push entirely
and signs the digest already in the registry. Re-packaging would not do —
`helm package` is not byte-reproducible, so a second package of identical
content hashes differently and the signature would attach to a copy nobody
pulls.

**Signed exactly as the images are**: keyless cosign, the workflow's GitHub
OIDC token, the same certificate identity (`release.yml` at that ref). The
`cosign verify` command §2 gives works against the chart with only the
reference changed.

**Two logins, because `helm` and `cosign` do not share a credential store.**
`helm registry login` writes `$XDG_CONFIG_HOME/helm/registry/config.json`;
cosign resolves credentials through go-containerregistry's default keychain,
which reads `~/.docker/config.json`. The job does both. This is not caution —
it is what the first real run cost: `helm push` succeeded against a registry
the job had authenticated to and `cosign sign` died on the next line with
`UNAUTHORIZED: unauthenticated`. `merge` never hit it because it logs in with
`docker/login-action`, which writes the file cosign reads.

**The whole job as a state machine.** Every transition below is one step of
`publish-chart` in
[../../.github/workflows/release.yml](../../.github/workflows/release.yml)
(the job is lines 392-527 as of 2026-09-19); the three edges that refuse are
labelled with what the reader will actually see in the run log.

```mermaid
stateDiagram-v2
    direction TB
    [*] --> Skipped: push to master
    note right of Skipped
        No edge chart, by design. Between
        releases the chart is a directory
        in a clone.
    end note
    Skipped --> [*]

    [*] --> ImagesMerged: push of a v* tag
    ImagesMerged --> ReadChartYaml: needs merge — all three<br/>images pushed and signed

    ReadChartYaml --> Refused: version or appVersion<br/>disagrees with the tag
    ReadChartYaml --> Linted: all three agree

    Linted --> Asked: helm lint, four value sets
    Linted --> Refused: a value set stops rendering

    Asked --> Refused: published AND signed —<br/>a real collision
    Asked --> Resume: published, NOT signed —<br/>a previous run died here
    Asked --> Undecidable: helm failed, but not<br/>with "not found"
    Asked --> Pushed: "not found" — never published

    Pushed --> Signed: cosign sign, keyless,<br/>over the manifest digest
    Resume --> Signed: sign the digest already<br/>in the registry, push nothing
    Signed --> [*]

    Refused --> [*]: red run, and the three<br/>images are already public
    Undecidable --> [*]: red run, nothing pushed
```

Three things the diagram is meant to make unmissable. **`Refused` is reachable
after the images are already public** — the chart is the last artifact, so a
guard that fires leaves a release with three published images and no chart.
**`Resume` is how a half-finished release is repaired**, and it is why a
re-run is now the right response to a signing failure rather than a wasted
one. And **`Undecidable` is a separate state from `Refused` on purpose**:
"the registry did not answer" is not "the chart is already there", and the job
stops rather than pushing past a question it could not get an answer to.

This section covers the mechanism; cutting a release, reading the guard's
output, and verifying the chart's signature are procedure, not mechanism, and
belong in [../runbooks/release.md](../runbooks/release.md).

## 3. What must exist before a pod can start

Both binaries refuse to start rather than start half-configured. Every item
here is a hard failure, not a degraded mode.

| Needed                                          | Supplied as                                           | Missing ⇒                                                                            |
| ----------------------------------------------- | ----------------------------------------------------- | ------------------------------------------------------------------------------------ |
| `VPAY_CONFIG`                                   | baked `ENV` in the image                              | exit 78                                                                              |
| `DATABASE_URL`                                  | Secret (`database.existingSecret`)                    | exit 78, **both** modes (it was a bare non-zero — `1` — until 2026-09-10, issue #87) |
| Every `${VAR}` in the config                    | Secret, `envFrom` (`rails.existingSecret`)            | exit 78, **both** binaries                                                           |
| The RS256 signing key                           | Secret, mounted file (`signingKey.existingSecret`)    | exit 78, **server only**                                                             |
| The two Ed25519 envelope keys (VP-3)            | Secret, mounted files (`envelopeKeys.existingSecret`) | exit 78, **server only**, wherever `/v1` or the management surface is mounted        |
| Postgres, reachable and migratable              | outside the chart entirely                            | exit 69                                                                              |
| `VPAY_WORKER_CONCURRENCY` ≤ 5, in `worker` mode | `worker.concurrency` in the chart                     | exit 78, **worker only** (new 2026-09-10, issue #63)                                 |

The envelope keys are what `/v1` answers are signed with, and the chart generates
none and fails the render unless `envelopeKeys.existingSecret` names a Secret
holding two different seeds (`_validate.tpl`; the guard
fixtures `envelope-keys-secret.yaml` and `envelope-keys-secret.2.yaml` prove it).
The worker does not mount them. Every merchant pins the two public halves.

The signing key is a _file_, never an environment value: that is how a
Kubernetes Secret reaches a pod, and migration `0010` dropped the column that
used to hold private key material so that the file is the only place it
exists.

**Sizing the worker, and the one number that is not free.** Each worker pod
opens one connection pool of `vpay_db::MAX_CONNECTIONS` (10) connections, and
`--worker-concurrency` is how many claim loops share it. The ceiling is 5 —
half the pool, because a webhook fan-out re-running after a crash holds two
of those connections at once — and the binary refuses more at boot rather
than CrashLoopBackOffing later; the chart's `worker-concurrency-pool` guard
refuses it earlier still, at `helm upgrade`. **Throughput above that is
`worker.replicaCount`, not concurrency**: jobs are leased with
`FOR UPDATE SKIP LOCKED`, so N replicas is the supported way to scale, and
each brings a pool of its own. N replicas also means N × 10 connections
against a Postgres whose own `max_connections` is typically 100 — the number
to watch when replicas go up. Nothing here has been profiled under load; what
_has_ been measured is the ceiling itself
([crash-safety.md](crash-safety.md#worker-concurrency-and-the-pool)).

## 4. Boot, in order

1. clap parses flags and environment (`vpay-config/src/cli.rs`).
2. `Config::load` reads the baked base file, then deep-merges
   `application-<profile>.yml` **if that file exists** — a missing overlay is
   silently fine, which is the single most dangerous thing on this page (see
   §6).
3. Every `${VAR}` is resolved from the process environment. An unresolved one
   is a named fatal error, never an empty string.
4. `Config::validate_all` refuses a configuration that would fail later at
   runtime instead of now.
5. The database connects and migrations run.
6. With no subcommand the process binds `VPAY_BIND` and starts serving; with
   `worker` it starts its claim loop. The shutdown signal handler is installed
   _first_, before any of the above **and before the subcommand is
   dispatched**, so a SIGTERM during boot is never lost — in either mode, and
   now by construction rather than by two `main`s agreeing.
7. **Last**, both bind `VPAY_OBSERVABILITY_BIND` and serve `/livez` +
   `/metrics` on it. The ordering is the entire meaning of `/livez`: a probe
   against a process that is still in steps 1–5, or about to exit 78, is
   _refused_ rather than answered `ok`. See §7a.

## 5. Shutdown

SIGTERM starts a drain bounded by `--shutdown-grace-seconds` (25 s by default).
Both binaries exit **non-zero when the deadline elapses**, i.e. a non-zero exit
means work was cut off, not that shutdown failed.

The Kubernetes side must therefore give the process more time than the process
gives itself: `terminationGracePeriodSeconds` (35) > `shutdownGraceSeconds`
(25) + margin. The chart makes that a template-time failure rather than a
comment — the `grace-period` guard.

There is **no `preStop` hook**. A sleep-based hook exists to cover a startup
race in which the process begins serving before it can handle a signal; that
race is already closed by installing the handler first.

## 6. Configuration overlays in Kubernetes: the `subPath` rule

The image bakes `config/` at `/config`. A ConfigMap mounted **at** `/config`
replaces the whole directory, the baked base file disappears, and the process
exits 78 naming a file it can no longer see.

So the overlay is mounted as a single file with `subPath`:

```text
/config/application.yml            <- baked into the image
/config/application-<profile>.yml  <- ConfigMap, subPath mount
```

`subPath` mounts do not track ConfigMap updates. That is consistent with
ADR-0003 (no hot reload) and the chart closes the loop with a
`checksum/config-overlay` pod annotation, so editing the overlay produces a
rolling restart rather than a change nothing picks up.

**What can still go wrong, and nothing catches it:** the process treats a
missing overlay as success. A typo in `VPAY_PROFILE` produces a pod that boots
cleanly on the image's baked _sandbox_ configuration — placeholder merchant
keys, WireMock rail hosts — and reports itself healthy. There is no diagnostic
because, from the process's point of view, nothing went wrong.

## 6a. Observability: two ports, thirteen names, and no scraper

**The second listener.** `--observability-bind` / `VPAY_OBSERVABILITY_BIND`,
default `0.0.0.0:9090`, on **both** binaries — the worker had no HTTP
listener of any kind before it. It serves exactly two paths and nothing else:

| Path                                    | Answers                                                  | Probe role                  |
| --------------------------------------- | -------------------------------------------------------- | --------------------------- |
| `GET /livez`                            | a static `ok`, no state, no database                     | **liveness**, both binaries |
| `GET /metrics`                          | Prometheus text exposition (`text/plain; version=0.0.4`) | —                           |
| `GET /healthz` (on `--bind`, port 8080) | `SELECT 1` against Postgres                              | **readiness**, server only  |

Why the split is exactly this way round: a liveness probe that fails on a
database outage restarts every pod in the deployment, repeatedly, and a
restart cannot fix a database. A readiness probe that fails on one correctly
takes the pod out of service. Why a second _port_ rather than two more
routes: `/metrics` names every rail this deployment talks to, every route
pattern it serves and every error code it has produced, and `--bind` is the
port an Ingress fronts. The NetworkPolicy admits 9090 from the monitoring
namespace only — a policy it can only express because the two are different
ports, where a path-based exclusion would depend on an ingress controller's
rule ordering staying correct forever.

**What is emitted.** Fifteen names (twelve until 2026-09-05, when issue
#47's `vpay_account_holder_lookups_total` landed, thirteen until
2026-10-22, when RFC-0013's `vpay_callback_endpoint_checks_total` did, and
fourteen until 2026-10-23, when RFC-0014's `vpay_provider_callbacks_total`
did; the heading keeps "thirteen" so links to it keep working), owned by
`vpay_core::metrics`, which describes them and installs no recorder — each
binary installs exactly one, beside its rustls provider. All fifteen have a
live seam:
`vpay_build_info`; `vpay_http_requests_total` and
`vpay_http_request_duration_seconds` (labelled by matched route _pattern_,
never a concrete path, and by one of nine methods or `other` — both label
sets are closed, because an unauthenticated caller controls both the path
and the method); `vpay_provider_requests_total` and
`vpay_provider_request_duration_seconds` (per _port call_, not per HTTP
request); `vpay_charge_transitions_total`; the three `vpay_jobs_*`; and
`vpay_error_events_total` / `vpay_alert_events_total`, incremented in the
same statements that write `alert = true` to the log so the two cannot
diverge. `vpay_webhook_deliveries_total` is emitted at the two points a
delivery attempt's outcome becomes durable in
`vpay_worker::webhooks::handle_deliver` / `record_failure`, once Step 5's
webhooks landed on this branch (this rebase pass).
`vpay_account_holder_lookups_total` is emitted once per
`GET /v1/account_holders`, by `vpay_api::v1::account_holders::retrieve`, on
every path including the refusals — its `outcome` label is the only thing
that tells `found` from `not_found`, which are both `200`, and **no label on
it carries the number looked up or the name returned**
([account-holder-lookup.md](account-holder-lookup.md)).
`vpay_callback_endpoint_checks_total{provider,state}` is emitted once per
rail per `ensure_callbacks` pass, by `vpay_worker::callbacks::run_pass`.
`present` and `created` are healthy, and so is an occasional `locked`;
`missing` or `failed` is a rail whose callbacks may not be arriving, so its
charges settle by polling alone; `drifted` is one with event types
unsubscribed; `foreign` is one whose callbacks arrive through an endpoint
vpay did not create. Since 2026-10-23 the chart alerts on it:
`VpayCallbackEndpointUnconfirmed` fires when a rail's passes confirmed no
endpoint (`present`, `created`, `foreign`) for `callbackEndpointWindow`
([runbooks/callback-endpoints.md](../runbooks/callback-endpoints.md)).
`vpay_provider_callbacks_total{provider,verdict}` is emitted once per rail
callback that names a charge this deployment holds, by
`vpay_api::provider_callback`, with the rail's own check's answer (RFC-0014):
`verified`, `verified_previous`, `not_checked` and `no_secret` pulled the
poll forward; `invalid` and `unavailable` did not. `invalid` with no
`verified` beside it is this deployment's own signing secret gone stale.
`verified_previous` counts webhooks that matched only
`credentials.callback_signing_secret_previous`: while it still increases a
rotation is in flight, and once it stops the previous secret can be removed
(every server boot warns while it is set). _(Five values until 2026-10-23,
when RFC-0014's security review split `verified_previous` out of
`verified`.)_ No alert reads it yet.
`docs/status.md`
names the seam for each.

**What an operator should know before trusting a dashboard.**

- `vpay_jobs_oldest_claimable_age_seconds` **goes negative on a healthy idle
  queue** — it is `now - min(run_at)` over unleased rows _including future
  ones_, so a deployment whose only queued work is the hourly sweep reports
  around `-3500`. Read it as "seconds until (negative) or since (positive)
  the next queued work was due". A `> 300` alert is unaffected; an `abs()`
  applied to make the graph tidy would hide the case it exists for.
- `vpay_build_info{git_sha}` is `unknown` unless the image was built with
  `--build-arg VPAY_GIT_SHA=…`. `release.yml` passes `github.sha`; every
  local build and `compose*.yml` do not, and nothing ever shells out to
  `git`.
- **Nothing has ever scraped any of this.** The chart's `ServiceMonitor` and
  `PrometheusRule` are both off by default, no cluster has run the chart, and
  no Prometheus has polled a vpay process. The series exist; the alerts on
  them have never been evaluated.
- `VpayProviderErrorRateHigh` counts **every** non-successful port call
  (`error_kind!=""`), which is what lets it fire during a rail outage
  (`provider_unavailable`) — and which also means an ordinary decline
  (`charge_declined`) counts against it. On mobile money that is a large,
  normal share of traffic, so expect this rule to fire on a healthy system
  until someone decides, with measured traffic, whether to exclude declines.
  See `docs/runbooks/provider-error-rate.md`.

**Traces: off unless a collector is configured (since 2026-11-27).** Step-6
decision (6) chose `metrics` + `metrics-exporter-prometheus` over the
OpenTelemetry SDK; [ADR-0039](../adr/0039-opentelemetry-through-the-sdk-and-generated-dashboards.md)
reverses that in part. With `OTEL_EXPORTER_OTLP_ENDPOINT` set, `serve` and
`worker` also export the same metric vocabulary, one server span per HTTP
request (route pattern, method, status: nothing else) and plain-worded logs
over OTLP/HTTP JSON; `/metrics` is unchanged, and with no endpoint nothing is
built. Every replica reports a `service.instance.id` of its own, so a metrics store keeps their series apart:
`OTEL_RESOURCE_ATTRIBUTES`' value if set, else the `HOSTNAME` environment variable (a pod's name, which
Kubernetes sets), else a UUID made at start (it changes at every restart, so set `HOSTNAME` or the attribute
where series should survive one). There is no span for a worker job or a rail call yet, so a slow
request is still seen in `vpay_http_request_duration_seconds` and not
decomposed below the request. [`vpay-telemetry`'s README](../../backends/crates/vpay-telemetry/README.md)
has the variables and what leaves; [`deploy/dashboards`](../../deploy/dashboards/README.md) the dashboards.

## 7. What guards the deployment

| Guard                                                                        | Where                                      | Catches                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| ---------------------------------------------------------------------------- | ------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 24 named `fail` guards                                                       | `deploy/helm/vpay/templates/_validate.tpl` | Value combinations that are well-typed and cannot work — see the chart README. _Said 15 until 2026-09-10, 19 until 2026-09-11 and **22 until 2026-09-16**, when ADR-0022 added `connection-budget`, `networkpolicy-management-ingress` and `networkpolicy-management-route` and retired `dashboard-not-templated`. The bullet further down this page was corrected on that date and this row was not, for one review pass. The count is the `expected_guards` list in the `helm-check` recipe, which is the copy `just helm-check` actually enforces_ |
| `helm lint` + `helm template` + `kubeconform -strict`                        | CI `deploy` job / `just helm-check`        | Malformed templates, objects that do not match their schema                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `limit-rps` assertion on the rendered Ingress                                | same                                       | The rate limit [ADR-0009](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0009-dashboard-oidc-provider.md) assumes exists silently disappearing                                                                                                                                                                                                                                                                                                                                                              |
| `ExtensionRef`-or-`vpay/rate-limited-by` assertion on the rendered HTTPRoute | same                                       | The same disappearance on the Gateway API path, where there is no annotation to grep for                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `/provider` routability, on both mechanisms                                  | same                                       | Every MTN MoMo and Orange Money callback answered by the ingress controller's 404, with no vpay log line — the chart's own defect until 2026-09-11                                                                                                                                                                                                                                                                                                                                                                                                    |
| `helm lint` + `helm template` as a subchart that sets `global`               | same                                       | The schema refusing Helm's reserved `global` key, which failed every wrapper chart that depended on this one ([#269](https://github.com/vaam-apps/vpay/issues/269)), while a render of the chart as the root stayed green                                                                                                                                                                                                                                                                                                                             |
| `Config::validate_all`                                                       | the process                                | Configuration that would fail at runtime                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |

The rate limit deserves its own sentence. ingress-nginx applies `limit-rps`
per Ingress object, so the chart renders two: `/v1`, and a tighter one for
`/v1/oauth/token` (an RSA verification plus a database write per request). The
limit is enforced per controller _replica_, so the effective global limit is
approximately `limit-rps × replicas` — an approximation, stated rather than
hidden.

**Added 2026-09-11: the rail callback was not routed by either mechanism, and
now is.** `POST /provider/{code}/callback` is mounted at the ROOT of vpay's
router — `vpay-api`'s `PROVIDER_NEST`, nested beside `/v1` and not inside it,
because it is unauthenticated — and the URL each rail is handed is derived
independently in `vpay-config` as
`{deployment.public_base_url}/provider/{code}/callback`. This chart routed
`/v1` and `/v1/oauth/token` and nothing else, so a deployment using it answered
every MTN MoMo and Orange Money callback with the ingress controller's 404:
vpay never received the request, logged nothing, and settlement degraded
silently to the poll ladder while every object reported healthy. Both
mechanisms now carry the prefix by default — a fourth Ingress object on one
side (per-object `limit-rps` and `whitelist-source-range`), a third rule on the
other — and `provider-callback-routable` refuses to turn it off without a
sentence saying what serves it instead. `deploy/helm/vpay/README.md`'s "The
rail callback" section is the full statement, including the one arm of that
guard which reads `config.overlay` rather than treating it as opaque.

**Added 2026-09-11: the rate-limit guarantee on the Gateway API path.** The chart can
now render `HTTPRoute`s instead of `Ingress`es (`route.enabled`), for a cluster
that runs a Gateway rather than ingress-nginx. Gateway API has no portable
rate-limit primitive — no core filter, nothing in the standard channel — so
there is no annotation for CI to grep and no number for the
`rate-limit-ordering` guard to compare. The chart therefore refuses to render a
route that says nothing about the limit at all: the `route-rate-limit` guard
requires either an `ExtensionRef` filter on the token rule (the controller's
own rate-limit object — Traefik's `Middleware`, Envoy Gateway's
`BackendTrafficPolicy`) or a one-line `route.rateLimitedBy` naming what else
enforces it, which is rendered onto the object as the `vpay/rate-limited-by`
annotation so CI can assert the rendered YAML carries one or the other. Neither
is checkable from the chart; what is refused is silence. Nothing has applied one
of these routes to a cluster — `deploy/helm/vpay/README.md`'s "Gateway API"
section is the full statement of what is and is not known.

## 8. Rotation and rollback

Each of these now has a runbook; this section is the summary, not the
procedure.

**Signing key.** Rotation is restart-based: `TokenManager` holds one key for
the life of the process. Update the Secret, restart the server Deployment.
**Rolling back to a retired `kid` crash-loops with exit 78**, not 69 —
`DbError::SigningKeyRetired`. Roll forward.
→ [../runbooks/rotate-signing-key.md](../runbooks/rotate-signing-key.md)

**Envelope keys.** Rotation needs no flag day, because every merchant pins both
public keys: hand merchants `next`'s public half first, then make `next` the new
`current`, generate a new `next`, update the Secret and restart the server
Deployment. An answer sealed under either pinned key verifies throughout; a
merchant that never learned `next` refuses the first answer after the swap, which
is the failure the order avoids. See
[signed-transport.md](signed-transport.md), "Where the keys come from".

**Rail credentials.** Update the Secret and restart both workloads; the worker
reads the same configuration as the server and will fail the same way if a
placeholder stops resolving.
→ [../runbooks/rotate-rail-credentials.md](../runbooks/rotate-rail-credentials.md),
which also carries [ADR-0010](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0010-merchant-auth-private-key-jwt.md)'s
dual-authority check for revoking a _merchant_ client (YAML `merchant_clients`
**and** `disabled_clients`).

**Deploys and rollbacks.** `helm upgrade --atomic`, the `grace-period` guard,
and the three things a rollback does not undo — a migration, a signing-key
rotation, and anything a rail already did.
→ [../runbooks/deploy-and-rollback.md](../runbooks/deploy-and-rollback.md)

**The database.** Backups, PITR and retention are
[ADR-0013](../adr/0013-database-backups-and-retention.md), which is
**proposed** — no backup of any vpay database has ever been taken. The chart
templates no Postgres (decision (9)), so this is an obligation on whoever
operates the database.
→ [../runbooks/restore-from-backup.md](../runbooks/restore-from-backup.md)

**Images.** Pin by digest for anything real. `images.<component>.digest`
renders `repo@sha256:…` and the chart refuses a malformed one at template time
rather than at pull time.

## 9. What the deployment cannot do yet

- ~~**Serve `/livez` or `/metrics`.**~~ Built on 2026-09-03 — see §6a. The
  chart's liveness probes now point at a listener that exists.
- **Be scraped.** The endpoint is real and no Prometheus has ever collected a
  sample from it: the `ServiceMonitor` is off by default and no cluster has
  run this chart. Every alert in the `PrometheusRule` is therefore still
  unevaluated, which is a different statement from "the metric is missing"
  and is the one that is now true.
- **Deploy the dashboard.** The chart templates no dashboard workload; see the
  chart README for why.
- **Serve the merchant MCP endpoint.** `deployment.surfaces` takes `mcp` since
  #377 merged on 2026-10-27 ([#377](https://github.com/vaam-apps/vpay/pull/377),
  [ADR-0033](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0033-mcp-is-the-primary-agent-surface.md)), and nothing in
  the chart, its values schema, its NetworkPolicy, its Ingress or compose sets
  it. `mcp` is not in `EnabledSurfaces::ALL`, so every workload here leaves
  `/mcp/v1` unmounted; setting it also needs `auth.methods` to permit
  `machine_tokens` (ADR-0037, `McpNeedsMachineTokens`). An `<release>-mcp` Deployment is ADR-0033 step 6, not
  built, and so is its place in the connection-budget guard.
- **Be pulled from anywhere.** ~~§2 describes a workflow that has never run.
  There is no image at `ghcr.io/vaam-apps/vpay-server`, none at `-worker`,
  none at `-dashboard`, and no signature to verify on any of them. Every
  `images.*.digest` a values file could pin today would be invented.~~
  **Corrected 2026-09-05:** §2's workflow has run 13 times on `master`, 12
  green, most recently `33929374661` (2026-09-04, head `33d6c25`), which
  pushed a signed manifest list for all four images of the time — `vpay-server`,
  `vpay-worker` (retired 2026-09-07, §1), `vpay-dashboard` and
  `vpay-checkout`. The bullet's _heading_
  survives its body: the images exist and nothing has pulled one. GHCR package
  visibility is unmeasured — `gh api "orgs/vaam-apps/packages"` needs a
  `read:packages` scope the available token lacks, and an anonymous
  `ghcr.io/token` request for `vaam-apps/vpay-server:pull` is refused — so
  whether a cluster could pull these is still unknown, and no `cosign verify`
  has read a certificate. A pinned digest is now measured rather than
  invented; that it resolves for someone else is not.
- **Prove any of the above in a cluster.** No cluster has run any of it.

---

## Status

**🟡 — designed, rendered, schema-validated, never applied.** Written
2026-09-03 (Step 6, block B). **Updated 2026-09-07 (issue #77): three images,
not four.**

The 2026-09-07 change is described in §1 and is a change to _what ships_, not
to what has been proven. Its evidence is `just helm-check` (chart lint, both
value sets rendered, every named guard firing, kubeconform over every rendered
object) and `just test-e2e` against a compose stack whose worker container runs
the `worker` subcommand of the server image.

**`args: ["worker"]` has still never been applied to a cluster**, exactly like
every other line of this chart. What _has_ been measured, in the review of the
same day, is the half that is the container runtime's rather than the
kubelet's — the ENTRYPOINT/CMD composition a rendered `args:` reduces to. On
the real `FROM scratch` image `just test-e2e` built (`Entrypoint =
["/vpay-server"]`, `Cmd = null`, `User = 65532:65532`), with one config file
mounted and `DATABASE_URL` pointed at a closed port:

| Rendered spec                                                  | `docker` equivalent                  | Result                                                                                                                                      |
| -------------------------------------------------------------- | ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------- |
| worker Deployment: `command: null`, `args: ["worker"]`         | `docker run IMG worker`              | exit **69**, having logged `provider adapters linked` and `job loop concurrency` — the job loop's own boot lines — then failing on Postgres |
| server Deployment: `command: null`, `args: null`               | `docker run IMG`                     | exit **78**, `--oauth-signing-key-file … is required` — the _serve_ path, from the same image and the same environment                      |
| the spelling the chart must **not** use: `command: ["worker"]` | `docker run --entrypoint worker IMG` | exit **127**, `exec: "worker": executable file not found in $PATH`                                                                          |

Two different exit codes and two different failure messages out of one image
and one env block is the argument selecting the mode, measured rather than
reasoned; and the third row turns the warning in `deployment-worker.yaml`'s
comment from a prediction into an observation.

**What that still does not cover**, and it is why the paragraph above is not
deleted: a kubelet, a `securityContext` with `readOnlyRootFilesystem`, a
`ServiceAccount`, the liveness and startup probes against the observability
port, and the `Recreate` strategy. The compose and Kubernetes spellings also
still differ (`command:` there, `args:` here, because Docker's `command` is
the CMD and Kubernetes' `command` is the ENTRYPOINT), so the _key_ that will
run in a cluster is one nothing has parsed but `helm template` and
`kubeconform`.

What exists:

- `deploy/helm/vpay` — chart, values, `values.schema.json`, 15 named template
  guards, and a `ci/` directory holding one values file per guard plus a
  "everything on" values file.
- `just helm-check` and CI's `deploy` job (the job runs the recipe, so the two
  cannot drift): `helm lint` × 2, `helm template` × 2, one `helm template` per
  guard file asserting a non-zero exit whose message names that guard, a grep
  for `nginx.ingress.kubernetes.io/limit-rps` on the rendered Ingress plus an
  ordering check, and `kubeconform -strict -summary` over both renders with
  the Prometheus CRD schemas from the datreeio catalog.
- **Updated 2026-09-11**, when the Gateway API path and the rail-callback fix
  landed together: 22 guards rather than 19, three renders rather than two (the third is `ci/values-route.yaml`,
  which needs `--api-versions gateway.networking.k8s.io/v1` because the two
  HTTPRoute templates are gated on `.Capabilities.APIVersions.Has`), and two
  further assertions — that the rendered HTTPRoute carries an `ExtensionRef`
  filter or the `vpay/rate-limited-by` annotation, and that the same values
  file renders no `HTTPRoute` at all without that flag. Measured on the
  authoring machine that day: **22 guards, all fired by name; 35 resources
  validated across the three renders — 35 valid, 0 invalid, 0 skipped.**
  Negative controls run for the new pair as well: neutering the
  `route-rate-limit` `fail` makes `just helm-check` report the guard did not
  fire, and deleting the token rule's `filters` block from
  `templates/httproute.yaml` makes the rendered-YAML assertion fail. The
  Ingress path's renders gain **exactly one object** against the parent
  commit's — the rail callback's `<release>-provider` — and are byte-identical
  once that one document is stripped; the default render, with
  `ingress.enabled: false`, is byte-identical outright.
- **Updated 2026-09-16 ([ADR-0022](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0022-surface-isolation-and-independent-scaling.md),
  status `Proposed`)**, and it is the largest change this chart has had since
  block B: a second server `Deployment` (`<release>-management`, `/dash/v1`
  and the staff routes, fixed replicas, deliberately **not** autoscaled), a
  `Deployment` for the dashboard frontend, a `HorizontalPodAutoscaler` for
  `<release>-server`, a second `PodDisruptionBudget`, a third
  `NetworkPolicy`, a third `ServiceMonitor`, and two per-tier overlay
  `ConfigMap`s that differ only in `deployment.surfaces`. **24 guards rather
  than 22** — `connection-budget` (the ADR's own load-bearing one:
  `(maxReplicas + management + worker) × 10` against
  `database.maxConnections − reservedConnections`, because an HPA can
  exhaust a Postgres connection budget without anyone re-reading the chart),
  `networkpolicy-management-ingress` and `networkpolicy-management-route` —
  with `dashboard-not-templated` retired, since the chart now writes the
  Deployment that guard existed to refuse. **Four renders rather than three**:
  `ci/values-route-networkpolicy.yaml` is the only one producing the
  `/dash/v1` HTTPRoute rule and the `-management` NetworkPolicy together, and
  `just helm-check` asserts the two agree — a published path whose Gateway
  the policy denies installs green and drops every request. **25 fixtures**
  rather than one per guard, because the harness now accepts `<guard>.<n>.yaml`
  variants and `connection-budget` has one per direction. Measured:
  **25 fixtures, 24 guards, all fired by name (24 expected); 68 resources
  across the four renders — 68 valid, 0 invalid, 0 skipped.** Negative
  controls for each new assertion, with their failure text, on
  [docs/status/verification/2026-09-16-adr-0022.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-16-adr-0022.md).
  **None of it has been applied to a cluster either**, which is the whole
  reason this page's verdict is still 🟡 — a `NetworkPolicy` is enforced by a
  CNI, and the guard above only keeps the chart from _claiming_ two
  contradictory things at once.
- Measured on the authoring machine, 2026-09-03: **15 guards, all fired by
  name; 20 resources validated across the two renders — 20 valid, 0 invalid,
  0 skipped.** Negative controls run: disabling the `grace-period` guard, and
  separately the `rate-limit-ordering` guard, makes `just helm-check` fail;
  deleting the `limit-rps` annotation from the template makes it fail. The two
  guards the review pass added were put through the same control — neutering
  the `fail` for `rails-egress-except`, then for `extra-env-collision`, makes
  the recipe report `guard '<name>' did not fire` and exit non-zero.
  Thirteen when block B landed; the Step 6 review pass added
  `rails-egress-except` (a rails egress `except` list missing
  `169.254.0.0/16`, i.e. a pod that can reach the cloud metadata endpoint)
  and `extra-env-collision` (a `server.extraEnv`/`worker.extraEnv` name that
  silently shadows one the chart sets — Kubernetes keeps the last entry, and
  for `DATABASE_URL` that means replacing a `secretKeyRef` with a literal).
  `just helm-check` now also asserts that the fifteen names it expects are
  exactly the fifteen files under `ci/guards/`, so deleting a guard _and_ its
  values file fails instead of passing quietly.
- **Updated 2026-10-08 ([#269](https://github.com/vaam-apps/vpay/issues/269))**:
  `values.schema.json` lists Helm's reserved top-level `global` key (an object,
  any keys; nothing in the chart reads it). The schema is
  `additionalProperties: false`, and Helm hands a parent chart's `global` to
  every subchart whether or not the parent sets it, so before this the chart
  could not be a dependency of any other chart: `helm lint` and `helm template`
  of the parent failed with `additional properties 'global' not allowed`. Every
  earlier check rendered this chart as the root and stayed green.
  `just helm-check` now builds `deploy/helm/fixtures/wrapper`, a real parent
  that depends on the chart by `file://` path and sets `global`, and asserts it
  lints, renders the same objects as the root default render, and still refuses
  an unknown key under `vpay:`. Reproduction, the before and after output and
  the negative controls are on
  [docs/status/verification/2026-10-08-chart-global-values.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-08-chart-global-values.md).
  Only the `file://` dependency is exercised; the published OCI chart has not
  been consumed as a dependency from a registry.

What does not exist, stated plainly:

- **No cluster has ever run this — not a real one, not kind.** A kind smoke
  test was deliberately excluded from this step (step-6 decision (9)). Nothing
  here is evidence about scheduling, admission, probe behaviour,
  `readOnlyRootFilesystem`, NetworkPolicy enforcement, PDB behaviour during a
  drain, or whether an ingress controller honours `limit-rps`. CI checks that
  the annotation is present in the rendered YAML. That is the entire claim.
- ~~**The liveness probes point at a listener that does not exist yet.**~~
  **Corrected 2026-09-03, same day:** block A landed `--observability-bind`,
  `/livez` and the worker's first HTTP listener, and both binaries' own
  `tests/cli.rs` prove the two paths answer on that port and 404 on the
  traffic port. This sentence is left struck through rather than deleted
  because the chart was written against the earlier state and a reader
  comparing the two should see that the gap closed rather than wonder whether
  it was ever real.
- **The `PrometheusRule`'s metrics exist; its rules have never been
  evaluated.** Block C landed the instrumentation the same day, so every
  query now names a series a scrape would find, with the label sets the
  queries select on. What has not happened is a scrape: no Prometheus has
  polled a vpay process, so no rule has ever fired, failed to fire, or been
  tested against real data. Every threshold is still _proposed_ rather than
  derived from traffic (step-6 decision (5)), and each rule carries a
  `provisional: "true"` label so this is visible in Alertmanager.
- ~~**The `release.yml` workflow now exists and has never run**~~ (Step 6,
  block A). **Corrected 2026-09-03 (Step 7): it has run four times on
  `master` — `33772512791`, `33784613048`, `33789060270`, `33792230539` —
  nine jobs each, all green.** That is the `type=raw,value=edge` path §2
  describes: three images × two native runner pools, the `imagetools create`
  merge, and the keyless `cosign sign` step, each of which ran and exited 0 on
  a GitHub runner. `aarch64-unknown-linux-musl` therefore _has_ been compiled,
  on `ubuntu-24.04-arm` — this bullet used to say it never had anywhere, and
  that sentence is gone rather than struck because it is simply no longer
  true ([ADR-0014](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0014-builder-host-musl-triple.md) still records why
  the `+crt-static` entry is needed). **What has still not happened** (corrected
  2026-09-19 — the first clause used to read "no `v*` tag has been pushed, so
  the semver tag path is unexercised", and three tags with three runs make
  that false; see [../runbooks/release.md](../runbooks/release.md) §6)**:**
  nobody has pulled
  any of these images or checked GHCR package visibility, so this repository
  has never observed an image at those names _from the outside_; and no
  `cosign verify` has been run, so no Fulcio certificate or Rekor entry has
  been read — see the "Image signing" row in
  [../status.md](../status.md). **Updated 2026-09-05: the count is now 13 runs,
  12 green** (latest `33929374661`, 2026-09-04, four images pushed and signed —
  the matrix builds three since 2026-09-07, and has not run since),
  **and GHCR visibility was attempted and could not be measured** — the org
  packages API needs a `read:packages` scope the token lacks and anonymous
  pull is refused, which shows the packages are not public but leaves "private"
  and "absent" indistinguishable from outside. The other two clauses — no `v*`
  tag, no `cosign verify` — remain true as written.
- [../runbooks/release.md](../runbooks/release.md) covers cutting a tag,
  verifying a signature and pinning a digest — written from the workflow file,
  never followed. **The deploy/rollback, key-rotation, rail-credential and
  restore runbooks now exist too** (block C, same day):
  [deploy-and-rollback.md](../runbooks/deploy-and-rollback.md),
  [rotate-signing-key.md](../runbooks/rotate-signing-key.md),
  [rotate-rail-credentials.md](../runbooks/rotate-rail-credentials.md),
  [restore-from-backup.md](../runbooks/restore-from-backup.md). **None of
  their `kubectl`/`helm` steps has been run against a cluster**, because no
  cluster has run vpay; the only part with evidence behind it is
  `restore-from-backup.md`'s SQL, executed against a scratch
  `postgres:16-alpine` with all 21 migrations applied, including a negative
  control on the ledger-balance check.
  [ADR-0013](../adr/0013-database-backups-and-retention.md) records the
  backup obligations and is **proposed** — no backup has ever been taken.
- **Added 2026-09-19: `release.yml` gained a `publish-chart` job (§2a),
  pushing `deploy/helm/vpay` to `oci://ghcr.io/vaam-apps/charts/vpay` on a
  `v*` tag. Its first real execution, on 2026-09-20, half-worked; its
  second, later the same day, worked end to end.** Tag `v0.2.2`, run
  `35491807158`: thirteen jobs green, `publish-chart` red. The chart **was
  pushed** — `charts/vpay:0.2.1` was in the registry and was **publicly
  pullable**, which an anonymous GHCR token confirmed — and `cosign sign` then
  failed with `UNAUTHORIZED: unauthenticated`, because `helm registry login`
  and cosign read different credential stores (§2a).

  That artifact was also **mislabelled**: it went up numbered `0.2.1` while
  `appVersion` was `0.2.2`, so it defaulted `images.*.tag` to a release it was
  not named for. **Nothing would ever have repaired it in place** — the
  resume path (§2a) keys on the version being released, and the next release
  is a later one — so rather than leave it published, unsigned and wrong,
  the maintainer deleted that package version from GHCR on 2026-09-20, the
  same day `0.3.0` published cleanly. `charts/vpay:0.2.1` no longer exists;
  there is nothing left to install by accident and nothing left to warn a
  reader away from.

  Three fixes followed, all on 2026-09-20: the second registry login
  ([#223](https://github.com/vaam-apps/vpay/pull/223)), release-please taking
  ownership of `Chart.yaml`'s `version:` so the mislabelling cannot recur
  ([#225](https://github.com/vaam-apps/vpay/pull/225)), and the guard's
  resume path (§2a). **The next tag, `v0.3.0` (run `35492982589`, `chore:
release master`), was their first execution, and it succeeded**: all
  fourteen jobs green, including `publish-chart` — the chart packaged,
  pushed, and signed. `0.3.0` and its signature are the only chart artifacts
  left in the registry now that `0.2.1` has been deleted.

  **Be precise about what `0.3.0` establishes and what it does not.** The
  registry now holds a chart that has been signed. But `cosign
verify` still has never been run against a chart manifest, or against
  anything else in this repository: it was attempted from an authoring
  machine and could not reach sigstore's TUF CDN
  (`tuf-repo-cdn.sigstore.dev`, `dial tcp: connect: connection refused`,
  twice). So what is established is that `0.3.0`'s signature exists and
  `cosign download signature` can find it, not that the Fulcio certificate
  identity or the Rekor entry have been checked. **Also be precise about
  what `v0.3.0` does not establish: it was a clean first-time publish — the
  guard's "not found → push" branch — not a resume.** The resume branch
  itself, the one that repairs a release stranded between push and
  signature, has still never fired in a real run; checking the guard's
  "published AND signed" branch against the real registry now that `0.3.0`
  is signed does confirm it correctly reports a collision, but that is a
  different branch from resume.

  No cluster has ever installed this chart, from a registry or any other way
  — that was already true above and stays true. See the Helm chart publishing
  row in [../status/infrastructure.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/infrastructure.md) and
  [../runbooks/release.md](../runbooks/release.md) §8 for the procedure.

**Added 2026-09-03 (Step 6, block C): the instrumentation §6a describes.**
All twelve metric names are now emitted, each at exactly one seam — thirteen
since 2026-09-05, when issue #47 added
`vpay_account_holder_lookups_total` with its seam in
`vpay_api::v1::account_holders::retrieve` (the
twelfth, `vpay_webhook_deliveries_total`, was described-but-unrecorded on the
pre-rebase branch, because Step 5's webhooks were not yet on it; wiring its
seam in `vpay_worker::webhooks::handle_deliver` is what this rebase pass
added), and the seams are asserted rather than described — `worker_e2e`
scrapes a real observability listener after a confirm has been driven to
`succeeded` through a WireMock MTN rail and asserts the exact series text for
the rail counter, all four charge-transition edges the poll ladder actually
produced, and the confirm's `/v1/payment_intents/{id}/confirm` route pattern;
`vpay-server`'s `tests/cli.rs` asserts
`vpay_http_requests_total{route="/healthz",…}` on the running binary;
`webhooks.rs`'s `the_ladder_walks_delivery_delay_and_then_succeeds` and
`a_delivery_past_the_last_rung_is_exhausted_and_not_rescheduled` scrape the
same listener and assert `vpay_webhook_deliveries_total{outcome="retry"} 3`,
`{outcome="succeeded"} 1` and `{outcome="exhausted"} 1` respectively. A live
`just demo` run then confirmed the series outside the test suite too:
`vpay_webhook_deliveries_total{outcome="succeeded"} 1` was present on a
`/metrics` scrape taken from inside the compose network after the demo's
webhook step delivered. What that does **not** establish, and what keeps this
page 🟡: no Prometheus has ever scraped a vpay process on a schedule, so no
rate, no histogram quantile and no alert rule has been evaluated against real
data; and ~~`vpay_build_info{git_sha}` reads `unknown` on every build anyone
has made, because `release.yml` — the only thing that passes a real one — has
never run.~~ **Corrected 2026-09-05: `release.yml` has run, and it does pass a
real one.** Run `33929374661`'s `build vpay-server (amd64)` step invokes
`docker buildx build … --build-arg
VPAY_GIT_SHA=33d6c253a232958604801518a08a2f34accb689c …`, so the published
`vpay-server` and `vpay-worker` images of that run carry
`vpay_build_info{git_sha="33d6c25…"}` rather than `unknown`. (`vpay-worker` is
retired as of 2026-09-07 — §1 — so that is the last build of it there will
be.) `unknown` remains
correct for every _local_ build, which is what `just release-dry-run` and
`compose` produce — and nobody has run a published image to read the series
off it, so this is read from the build command rather than from a scrape.
