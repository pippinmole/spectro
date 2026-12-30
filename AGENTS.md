# Spectro

A Windows tray app that switches NVIDIA display colours. `ROADMAP.md` lists what
is left to build and what is out of scope. `design/SPEC.md` decides how the UI
looks.

## Rules

- Never touch a game: no injection, hooks inside games, overlays, memory reads or
  handles to game processes.
- Always leave the display as it was found. Turning a profile off, or a game
  losing focus, applies Default, never the previous profile.
- The tray process owns all display state and never loads GPUI. Settings is the
  same exe run with `--settings`. Keep GPUI types inside `ui`.
- Keep `unsafe` inside `platform-win`, with a safety comment on every block.
- Do not invent NVAPI IDs or struct layouts. Cite a source.
- Mark anything not tested on real hardware as unverified. A successful driver
  call does not prove what is on screen.
- Ship no game-branded profiles, and never write "undetectable" or "ban-safe".
- No webview, .NET runtime or telemetry.
- Pin exact GPUI versions: it is pre-1.0 and has breaking changes.

| Crate | Purpose |
|---|---|
| `core` | Profiles, config, ramp maths, switching rules, `DisplayBackend` trait, mock |
| `platform-win` | NVIDIA driver calls, Windows displays, tray icon and the pipe |
| `ui` | Settings window |
| `app` | The `spectro` binary |
| `probe` | Command-line tool to test the NVIDIA code on real hardware |

## Other people's code

Spectro is GPL-3.0-or-later. The colour code builds on
[NvidiaColorProfile](https://github.com/Cristiaaaaan/NvidiaColorProfile) and
[nvBrightness](https://github.com/pbatard/nvBrightness), both GPL-3.0-or-later:
keep their notices. Do not copy from
[tarkov-auto-nvidia-settings](https://github.com/portyporty/tarkov-auto-nvidia-settings)
(no licence) or ScreenTuner (noncommercial). Check the licence of anything else
first.

## Branches and commits

The main branch is `main`. Work on a branch and never commit to `main` directly.

Use the same prefix for branch names and commit messages:

| Prefix | For |
|---|---|
| `feat` | New behaviour |
| `fix` | Bug fixes |
| `refactor` | Code changes that keep behaviour the same |
| `test` | Tests only |
| `docs` | Documentation only |
| `ci` | CI workflows |
| `chore` | Everything else: tooling, dependencies, housekeeping |

- Branches: `feat/tray-menu`, `fix/restore-after-sleep`
- Commits: `feat: add the tray menu`, `fix: restore colours after sleep`

## Running it

```sh
cargo run -p app                             # tray and window; changes real colours on Windows
cargo run -p app -- --reset                  # default colours, if the screen is unreadable
cargo run -p ui --example demo -- rejected   # one state of the window, sample data
```

## Releasing

Only when the user asks, with `/release`. It runs `scripts/release.sh`, which sets
the version through a pull request and tags `main`. The tag makes `release.yml`
build x64 and ARM64 and publish both with checksums. After changing the script,
run `scripts/test-release.sh`.

Release notes list pull requests by title, so write titles for users.

## Before committing

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace
```

The Windows line needs `llvm-rc` on a Mac (`brew install llvm`). After changing
the window, look at every state:

```sh
cargo run -p ui --example demo -- --shots target/shots
```
