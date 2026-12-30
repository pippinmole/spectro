#!/usr/bin/env bash
# Releases a version of Spectro. The `release` skill runs these in order.
#
# Everything works on GitHub's `main`, never on the files checked out here.
set -euo pipefail

usage="Usage: scripts/release.sh <command>

  next                         Suggest the next version
  notes <version>              Show the release notes, without publishing
  prepare <version> [--dry-run]  Open a pull request that sets the version
  tag <version> [--dry-run]    Tag main, which builds and publishes the release"

fail() {
  echo "$*" >&2
  exit 1
}

number='(0|[1-9][0-9]*)'
is_version() { [[ $1 =~ ^$number\.$number\.$number$ ]]; }

# Whether version $1 is newer than version $2.
newer() {
  local IFS=.
  # shellcheck disable=SC2086 # Splits both versions into six numbers.
  set -- $1 $2
  if (($1 != $4)); then (($1 > $4)); elif (($2 != $5)); then (($2 > $5)); else (($3 > $6)); fi
}

# The newest released version, or the newest one before version $1.
last_release() {
  local tag version last=""
  for tag in $(git tag --list 'v*'); do
    version=${tag#v}
    is_version "$version" || continue
    if [[ ${1:-} ]] && ! newer "$1" "$version"; then continue; fi
    if [[ -z $last ]] || newer "$version" "$last"; then last=$version; fi
  done
  echo "$last"
}

main_version() { git show origin/main:Cargo.toml | sed -n 's/^version = "\(.*\)"$/\1/p'; }

check_local_changes() {
  [[ -z $(git status --porcelain) ]] || fail "There are uncommitted changes, which would not be in the release."
  if git rev-parse -q --verify refs/heads/main > /dev/null; then
    [[ -z $(git rev-list origin/main..main) ]] || fail "Your main has commits that are not on GitHub."
  fi
}

check_unreleased() {
  local last
  last=$(last_release)
  [[ -z $(git tag --list "v$version") ]] || fail "v$version already exists. Tags are never moved or reused."
  if [[ $last ]]; then newer "$version" "$last" || fail "$version is not newer than v$last."; fi
}

next() {
  local last current subjects major minor patch
  last=$(last_release)
  current=$(main_version)
  # The version on main is still waiting to be released.
  if [[ -z $last ]] || newer "$current" "$last"; then
    echo "$current"
    return
  fi
  subjects=$(git log --no-merges --format=%s "v$last..origin/main")
  [[ $subjects ]] || fail "Nothing has changed since v$last."
  IFS=. read -r major minor patch <<< "$last"
  if ((major > 0)) && grep -qE '^[a-z]+(\([^)]*\))?!:' <<< "$subjects"; then
    echo "$((major + 1)).0.0"
  elif grep -qE '^(feat(\([^)]*\))?|[a-z]+(\([^)]*\))?!):' <<< "$subjects"; then
    echo "$major.$((minor + 1)).0"
  else
    echo "$major.$minor.$((patch + 1))"
  fi
}

notes() {
  local previous
  previous=$(last_release "$version")
  set -- -f "tag_name=v$version" -f "target_commitish=$(git rev-parse origin/main)"
  if [[ $previous ]]; then set -- "$@" -f "previous_tag_name=v$previous"; fi
  gh api 'repos/{owner}/{repo}/releases/generate-notes' "$@" --jq .body
}

prepare() {
  local branch="chore/release-v$version" title="chore: release v$version"
  check_local_changes
  check_unreleased
  if [[ $(main_version) == "$version" ]]; then
    echo "main is already $version, so there is nothing to prepare."
    return
  fi
  [[ -z $(git ls-remote origin "refs/heads/$branch") ]] || fail "The branch $branch already exists on GitHub."

  tree=$(mktemp -d)
  trap 'git worktree remove --force "$tree"' EXIT
  git worktree add -q --detach "$tree" origin/main
  (
    cd "$tree"
    awk -v v="$version" '/^version = "/ { $0 = "version = \"" v "\"" } 1' Cargo.toml > Cargo.toml.new
    # Our own crates are the packages without a source.
    awk -v v="$version" 'BEGIN { RS = ""; ORS = "" }
      NR > 1 { print "\n\n" }
      /^\[\[package\]\]/ && !/\nsource = / { sub(/\nversion = "[^"]*"/, "\nversion = \"" v "\"") }
      { print }
      END { print "\n" }' Cargo.lock > Cargo.lock.new
    mv Cargo.toml.new Cargo.toml
    mv Cargo.lock.new Cargo.lock
    if [[ $dry_run ]]; then
      git --no-pager diff --unified=0
      echo "Would open the pull request \"$title\"."
      return
    fi
    git commit -qam "$title"
    git push -q origin "HEAD:refs/heads/$branch"
    # .github/release.yml leaves this label out of the release notes.
    gh label create release --force --color ededed --description "Sets the version for a release" > /dev/null
    gh pr create --base main --head "$branch" --title "$title" --label release \
      --body "Sets the version for the next release. Tagging it publishes the release."
  )
}

tag() {
  local current commit ci
  check_local_changes
  check_unreleased
  current=$(main_version)
  [[ $current == "$version" ]] || fail "main is at $current, not $version. Run prepare first, and merge its pull request."
  commit=$(git rev-parse origin/main)
  ci=$(gh run list --workflow ci.yml --event push --commit "$commit" --limit 1 --json status,conclusion \
    --jq '.[0] | if .status == "completed" then .conclusion else .status end')
  [[ $ci == success ]] || fail "CI has not passed on main at ${commit:0:7}. It says: ${ci/null/not started}."
  if [[ $dry_run ]]; then
    echo "Would tag ${commit:0:7} as v$version."
    return
  fi
  git tag -a "v$version" -m "Spectro $version" "$commit"
  git push -q origin "refs/tags/v$version"
  echo "Pushed v$version at ${commit:0:7}. The Release workflow now builds and publishes it."
}

command=${1:-}
version=${2:-}
dry_run=""
if [[ ${3:-} == --dry-run ]]; then dry_run=1; elif [[ ${3:-} ]]; then fail "$usage"; fi

case $command in
  next) ;;
  notes | prepare | tag) is_version "$version" || fail "The version must be three numbers, such as 0.2.0." ;;
  *) fail "$usage" ;;
esac

cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
git fetch -q --tags origin main
"$command"
