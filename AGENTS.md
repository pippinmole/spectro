# Gammatray

Read `PLAN.md` before starting work: it decides architecture, scope and
behaviour. `design/SPEC.md` decides how the UI looks.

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
