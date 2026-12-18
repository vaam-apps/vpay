# vpay Helm chart

Renders the vpay workloads and the Kubernetes objects around them: the API server and the job worker always; the
management tier, the checkout page and the admin dashboard when their own `.enabled` flag says so.

`-server`, `-management` and `-worker` run **one image**, `ghcr.io/<ns>/vpay-server`. The worker Deployment passes
`args: ["worker"], and `-management`(ADR-0022, off by default) is the`serve`mode with`deployment.surfaces`forced to`[management]`. `images.worker`no longer exists; a values file that sets it is refused by`values.schema.json`.

- [Install from a checkout](docs/install.md)
- [Install a released chart from the registry](docs/registry.md)
- [A minimal `my-values.yaml`](docs/values.md) and [the chart as a dependency](docs/dependency.md)
- [Two configuration traps](docs/config.md)
- [Secrets: the chart creates none](docs/secrets.md)
- [Postgres](docs/postgres.md)

Every value is in [values.yaml](values.yaml); [values.schema.json](values.schema.json) refuses one it does not know. The
guide for people is at [vpay-oss.vaam.store](https://vpay-oss.vaam.store).
