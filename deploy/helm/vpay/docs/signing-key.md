# The signing key and its rotation

It is mounted on the server Deployment only: the worker issues no token, and mounting it would widen its blast radius. Both
spellings of handing the worker the key are refused (`vpay-server worker --oauth-signing-key-file` by clap, and
`vpay-server --oauth-signing-key-file … worker` by `vpay_config::cli`'s `SERVE_ONLY_FLAGS`). That is defence in depth.
`VPAY_OAUTH_SIGNING_KEY_FILE` in the environment is ignored, not refused, so a shared env block does not crash-loop a
worker. What keeps the key away is the volume list in `deployment-worker.yaml`, and the chart sets no such variable.

## `signingKey.defaultMode` is `0440`

A Secret volume under `fsGroup` is owned `root:<fsGroup>` and the pods run as UID 65532, so `0400` leaves the file
unreadable by the only process in the image (exit 78 naming a file it sees and cannot open). This follows Kubernetes'
documented ownership rule, and has **not been observed in a running pod**. The step-6 design says `0400`; this departs from it.

## Rotation

Restart-based: `TokenManager` holds one key for the process lifetime. Update the Secret, then
`kubectl rollout restart deploy/<release>-server`. Rolling back to a retired `kid` crash-loops with exit 78
(`DbError::SigningKeyRetired`): roll forward, never back.

Back to the [chart](../README.md).
