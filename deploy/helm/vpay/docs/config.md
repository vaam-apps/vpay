# Two configuration traps

**1. The overlay is mounted with `subPath`, and must be.** `backends/Dockerfile` bakes `config/` into the image at
`/config`. Mounting a ConfigMap _at_ `/config` replaces the directory, the baked `application.yml` vanishes, and the
process exits 78. The chart mounts one file at `/config/application-<profile>.yml`.

So the mounted file does not update when the ConfigMap changes. That is fine (ADR-0003 has no hot reload), and a
`checksum/config-overlay` annotation on both pod templates turns an overlay edit into a rolling restart.

**2. A missing or wrong-named overlay is not an error.** `Config::load_with_env` merges the overlay only `if
overlay_path.is_file()`. A typo in `config.profile` boots on the image's baked sandbox configuration (placeholder
merchant keys, WireMock rail hosts) and says nothing. The `overlay-empty` guard catches only an empty ConfigMap, and the
image has no shell, so check the rendered mount path against `VPAY_PROFILE` before you install.

The OP's issuer comes from the overlay's `deployment.public_base_url`. There is no environment variable for it.

Back to the [chart](../README.md).
