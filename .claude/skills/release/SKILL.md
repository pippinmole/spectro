---
name: release
description: Publish a new version of Spectro to GitHub Releases.
argument-hint: "[version]"
disable-model-invocation: true
---

# Release Spectro

Publishes version `$ARGUMENTS`, or the suggested one if that is empty. Run
`scripts/release.sh` for each step. Never tag or create a release by hand, and
never work around a refusal: tell the user what it said.

1. **Pick the version.** If none was given, run `scripts/release.sh next`.
2. **Ask once.** Run `scripts/release.sh notes <version>`, then show the user the
   version and those notes word for word. If the app cannot do its job yet (see
   `ROADMAP.md`), say so. Wait for a clear yes. That yes covers every step below,
   including merging the version pull request.
3. **Prepare.** Run `scripts/release.sh prepare <version>`. If it opened a pull
   request, wait for its checks and merge it with
   `gh pr merge <number> --merge --delete-branch`. Checks take a few seconds to
   appear, so "no checks reported" means wait. Never merge with a failed check.
4. **Wait for CI on `main`.** Merging starts a new run. Watch the one for the
   latest commit on GitHub's `main`.
5. **Check the notes again.** If they differ from what the user approved, someone
   merged something since. Show the new notes and ask again.
6. **Tag.** Run `scripts/release.sh tag <version>`.
7. **Watch the Release workflow** for that tag until it ends.
8. **Check the result** with
   `gh release view v<version> --json url,isPrerelease,assets`. It should have
   `spectro-windows-x64.exe`, `spectro-windows-arm64.exe` and `SHA256SUMS.txt`.
   Give the user the link.

Watch runs with `gh run watch <id> --exit-status` in the background.

## If the build fails

Nothing has been published. Read the failed step first.

- **Not caused by the code**, such as a network error: `gh run rerun <id> --failed`.
- **Anything else**: fix it through a pull request, then release the next patch
  version. Never move, delete or reuse a tag.
