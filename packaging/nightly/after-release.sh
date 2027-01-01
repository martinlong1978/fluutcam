#!/usr/bin/env bash
# The commit on main after a release (#278): the released notes, the notes of
# the next version cleared, the version raised; then a CI run for it. A push
# with GITHUB_TOKEN starts no CI, so ci.yml is started by hand, without the
# macOS tests. Safe to run again. Run in a checkout of main with the whole
# history; it resets that checkout to origin/main.
#
#   after-release.sh <version>
set -euo pipefail

version=$1
subject="Next beta after $version (#278)"
git config user.name "github-actions[bot]"
git config user.email "41898282+github-actions[bot]@users.noreply.github.com"

done=false
for attempt in 1 2 3 4 5; do
  git fetch --quiet origin main
  git fetch --quiet --force --tags origin
  git reset --quiet --hard origin/main
  result=$(cargo xtask after-release --version "$version")
  if [ "$result" != "changed=true" ]; then
    echo "main is past $version already: no commit." >> "$GITHUB_STEP_SUMMARY"
    done=true
    break
  fi
  # The lock files must still fit the manifests.
  cargo metadata --locked --format-version 1 > /dev/null
  cargo metadata --locked --format-version 1 --manifest-path fuzz/Cargo.toml > /dev/null
  git add -A
  git commit --quiet -m "$subject"
  if git push origin HEAD:main; then
    echo "Pushed \"$subject\" to main." >> "$GITHUB_STEP_SUMMARY"
    done=true
    break
  fi
  echo "main moved; trying again ($attempt)"
done
if [ "$done" != "true" ]; then
  echo "::error::could not push the commit after $version to main"
  exit 1
fi

git fetch --quiet origin main
head=$(git rev-parse origin/main)
if [ "$(git log -1 --format=%s "$head")" = "$subject" ]; then
  runs=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/ci.yml/runs?head_sha=$head&per_page=1" --jq .total_count)
  if [ "$runs" -eq 0 ]; then
    gh workflow run ci.yml --repo "$GITHUB_REPOSITORY" --ref main -f macos=false
    echo "Started CI for the new commit." >> "$GITHUB_STEP_SUMMARY"
  fi
fi
