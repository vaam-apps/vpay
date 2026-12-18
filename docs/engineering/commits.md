# Commits and pull requests

- Conventional commits (`feat:`, `fix:`, `docs:`, `chore:`, `refactor:`). The **pull request title** is the one that matters: the repository squash-merges with `PR_TITLE`, which becomes the subject on `master`, and `.github/workflows/pr-title.yml` enforces it. `wip:` is fine inside your branch, not as a title.
- A PR that changes behaviour an agent has to know about opens its companion PR against [vaam-apps/vpay-skills](https://github.com/vaam-apps/vpay-skills) and links the two.
- `cargo xtask ci` passes locally before review.

## Before you open a PR

```bash
cargo xtask fmt
cargo xtask ci
```

Then ask the one question this repository cares about most: **does anything I wrote imply something works that I have not
seen work?** If so, fix the claim, not just the code.

Back to the [rules](../engineering-rules.md).
