# Releasing: traps

**One-time setup.** A GitHub App with `contents: write` and `pull-requests: write`, stored as `RELEASE_PLEASE_APP_CLIENT_ID`
(the App's **Client ID**, `Iv23li…`, not its numeric App ID: `actions/create-github-app-token` deprecated `app-id` for
`client-id`) and `RELEASE_PLEASE_APP_PRIVATE_KEY`. Not optional: GitHub raises no workflow events for anything done with
the default `GITHUB_TOKEN`, so the tag would be created, `release.yml` would never run, and nothing would fail to say so.

**A bare-string `extra-files` entry is a trap.** release-please infers an updater from the file extension, and `.yaml` and
`.yml` get `GenericYaml('$.version')`, which reparses and re-serialises the document. On `v0.1.1` that turned
`deploy/helm/vpay/Chart.yaml` from 48 lines into 13 (comments gone), set its `version:` from 0.2.0 down to 0.1.1, and left
`appVersion` alone because the `x-release-please-version` annotation had been serialised away. The Flutter `pubspec.yaml`
lost its comments the same way. Write every entry as `{"type": "generic", "path": …}`; `cargo xtask verify-versions` refuses
a bare string.

**Known gap.** Merge commits are enabled and `merge_commit_title` is `MERGE_MESSAGE`, so a PR merged that way lands as
`Merge pull request #N …`, which release-please ignores (its commit subjects count). Squash is the path `pr-title.yml` covers.

Back to [releasing](releasing.md).
