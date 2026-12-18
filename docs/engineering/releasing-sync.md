# Releasing: what is synced

**Synced by release-please** on the release branch: `Cargo.lock`, the Flutter example's `pubspec.lock` version line
(byte-identical to `flutter pub get`, no SDK needed) and `Chart.yaml`'s `version:`. The chart cannot be released independently
of the application: `release.yml` asserts `version == appVersion == tag`. `publish-chart` pushes `deploy/helm/vpay` to
`oci://ghcr.io/vaam-apps/charts/vpay`, and its guard fails the release if that version is already published, because `helm
push` overwrites an OCI tag silently ([deployment](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/deployment.md), section 2a).

**The first tag.** `.release-please-manifest.json` seeds `0.1.0`, so the next release is `0.1.1` or `0.2.0`. For exactly
`v0.1.0`, put `Release-As: 0.1.0` in a commit footer. That is the maintainer's call.

Back to [releasing](releasing.md).
