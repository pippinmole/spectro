#!/usr/bin/env bash
# Tests release.sh against throwaway repositories and a fake `gh`.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
export GIT_CONFIG_GLOBAL="$temp/gitconfig" GIT_CONFIG_NOSYSTEM=1
git config --global user.name Test
git config --global user.email test@example.com
git config --global init.defaultBranch main
git config --global advice.detachedHead false

mkdir "$temp/bin"
cat > "$temp/bin/gh" <<'GH'
#!/usr/bin/env bash
echo "$*" >> "$GH_LOG"
case "$1 $2" in
  "run list") echo "$CI" ;;
  "pr create") echo "https://example.com/pull/1" ;;
  "label create") ;;
  api\ *) echo "the notes" ;;
  *) echo "unexpected: gh $*" >&2; exit 1 ;;
esac
GH
chmod +x "$temp/bin/gh"
export PATH="$temp/bin:$PATH"

count=0
failures=0

# Each test starts from a pushed `main` at version 0.1.0, with CI passing.
start() {
  name=$1
  count=$((count + 1))
  problem=""
  dir="$temp/$count"
  export GH_LOG="$dir/gh.log" CI=success
  mkdir "$dir"
  : > "$GH_LOG"
  git init -q --bare "$dir/remote"
  git init -q "$dir/repo"
  cd "$dir/repo"
  git remote add origin "$dir/remote"
  mkdir scripts
  cp "$here/release.sh" scripts/
  printf '[workspace.package]\nversion = "0.1.0"\nedition = "2024"\n\n[workspace.dependencies]\nserde = { version = "0.1.0" }\n' > Cargo.toml
  printf 'version = 4\n\n[[package]]\nname = "app"\nversion = "0.1.0"\ndependencies = [\n "serde",\n]\n\n[[package]]\nname = "serde"\nversion = "0.1.0"\nsource = "registry"\n' > Cargo.lock
  git add -A
  commit "Initial commit"
}

commit() {
  git commit -q --allow-empty -m "$1"
  git push -q origin main
}

released() {
  git tag -a "$1" -m "$1"
  git push -q origin "$1"
}

run() {
  status=0
  output=$(scripts/release.sh "$@" 2>&1) || status=$?
}

bad() { problem="${problem:-$1}"; }
prints() { [[ $status == 0 && $output == *"$1"* ]] || bad "expected success with '$1', got $status: $output"; }
refuses() { [[ $status != 0 && $output == *"$1"* ]] || bad "expected a refusal with '$1', got $status: $output"; }
same() { [[ $1 == "$2" ]] || bad "expected '$2', got '$1'"; }
called() { grep -qF -- "$1" "$GH_LOG" || bad "gh was not called with '$1': $(cat "$GH_LOG")"; }
not_called() { ! grep -qF -- "$1" "$GH_LOG" || bad "gh was called with '$1'"; }
remote_refs() { git ls-remote origin | awk '{print $2}' | grep -v '\^{}$' | tr '\n' ' '; }
nothing_pushed() { same "$(remote_refs)" "HEAD refs/heads/main "; }

finish() {
  if [[ $problem ]]; then
    failures=$((failures + 1))
    printf 'FAILED  %s\n        %s\n' "$name" "$problem"
  else
    printf 'ok      %s\n' "$name"
  fi
}

start "next: the first release uses the version in Cargo.toml"
run next; prints 0.1.0; finish

start "next: fixes raise the last number"
released v0.1.0; commit "fix: a bug"; commit "docs: a page"
run next; same "$output" 0.1.1; finish

start "next: a feature raises the middle number"
released v0.1.0; commit "feat(ui): a button"; commit "fix: a bug"
run next; same "$output" 0.2.0; finish

start "next: a breaking change raises the middle number before 1.0"
released v0.1.0; commit "fix!: a new config format"
run next; same "$output" 0.2.0; finish

start "next: a breaking change raises the first number from 1.0"
released v1.2.3; commit "feat(core)!: a new config format"
run next; same "$output" 2.0.0; finish

start "next: compares versions as numbers"
released v0.9.0; released v0.10.0; commit "fix: a bug"
run next; same "$output" 0.10.1; finish

start "next: refuses when nothing has changed"
released v0.1.0
run next; refuses "Nothing has changed since v0.1.0"; finish

start "prepare: opens a labelled pull request that changes only our versions"
commit "feat: a button"
run prepare 0.2.0; prints "https://example.com/pull/1"
called "pr create --base main --head chore/release-v0.2.0 --title chore: release v0.2.0 --label release"
git fetch -q
same "$(git diff --unified=0 origin/main origin/chore/release-v0.2.0 | grep -c '^+version = "0.2.0"$')" 2
same "$(git diff --numstat origin/main origin/chore/release-v0.2.0 | tr '\t\n' '  ')" "1 1 Cargo.lock 1 1 Cargo.toml "
same "$(git log -1 --format=%s origin/chore/release-v0.2.0)" "chore: release v0.2.0"
finish

start "prepare: leaves the current checkout alone"
git switch -qc feat/other
run prepare 0.2.0; prints "pull/1"
same "$(git branch --show-current) $(git status --porcelain) $(git worktree list | wc -l | tr -d ' ')" "feat/other  1"
finish

start "prepare: does nothing when the version is already right"
run prepare 0.1.0; prints "already 0.1.0"; nothing_pushed; not_called "pr create"; finish

start "prepare: refuses a version that is not three numbers"
for version in 1.0 v0.2.0 0.2.0-beta 0.02.0 ""; do run prepare "$version"; refuses "three numbers"; done
nothing_pushed; finish

start "prepare: refuses a version that is not newer"
released v0.3.0
run prepare 0.2.0; refuses "not newer than v0.3.0"; finish

start "prepare: refuses to start twice"
run prepare 0.2.0; run prepare 0.2.0; refuses "already exists"; finish

start "prepare: refuses uncommitted changes"
echo >> Cargo.toml
run prepare 0.2.0; refuses "uncommitted changes"; nothing_pushed; finish

start "prepare: refuses when main has unpushed commits"
git commit -q --allow-empty -m "feat: not pushed"
run prepare 0.2.0; refuses "not on GitHub"; nothing_pushed; finish

start "prepare: a dry run pushes nothing"
run prepare 0.2.0 --dry-run; prints "Would open"; nothing_pushed; not_called "pr create"; finish

start "tag: tags the commit on GitHub's main"
git switch -qc feat/other; git commit -q --allow-empty -m "feat: elsewhere"
run tag 0.1.0; prints "Pushed v0.1.0"
same "$(git ls-remote origin 'refs/tags/v0.1.0^{}' | cut -f1)" "$(git rev-parse origin/main)"
called "--commit $(git rev-parse origin/main)"
finish

for state in failure in_progress null cancelled; do
  start "tag: refuses when CI is $state"
  export CI=$state
  run tag 0.1.0; refuses "CI"; nothing_pushed; finish
done

start "tag: refuses a version that main does not have"
run tag 0.2.0; refuses "main is at 0.1.0"; nothing_pushed; finish

start "tag: refuses a version that is already out"
released v0.1.0; commit "fix: a bug"
run tag 0.1.0; refuses "v0.1.0 already exists"; finish

start "tag: refuses uncommitted changes"
echo >> Cargo.toml
run tag 0.1.0; refuses "uncommitted changes"; nothing_pushed; finish

start "tag: a dry run pushes nothing"
run tag 0.1.0 --dry-run; prints "Would tag"; nothing_pushed
same "$(git tag)" ""; finish

start "notes: compares with the release before"
released v0.1.0; released v0.2.0; released v0.10.0
run notes 0.10.0; prints "the notes"; called "tag_name=v0.10.0"; called "previous_tag_name=v0.2.0"; finish

start "notes: the first release has nothing to compare with"
run notes 0.1.0; prints "the notes"; not_called "previous_tag_name"; finish

start "explains itself when the command is wrong"
run publish; refuses "Usage"; run; refuses "Usage"; finish

echo
echo "$((count - failures)) of $count passed"
[[ $failures == 0 ]]
