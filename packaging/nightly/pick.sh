#!/usr/bin/env bash
# What does the nightly do tonight? (#278) Asks GitHub for the green CI runs,
# the published releases and the running release workflows, and lets
# `cargo xtask nightly-pick` decide. Writes mode, sha, version and reason to
# $GITHUB_OUTPUT. Run in a checkout of main with the whole history.
set -euo pipefail

tmp=$(mktemp -d)
api="repos/$GITHUB_REPOSITORY/actions/workflows"
git fetch --quiet --force --tags origin

# The trees with a green run. A run by hand counts: the commit after a release
# has no other.
for page in 1 2; do
  gh api "$api/ci.yml/runs?status=success&per_page=100&page=$page" --jq \
    '.workflow_runs[] | select(.event == "push" or .event == "workflow_dispatch") | .head_commit.tree_id'
done > "$tmp/green"
gh release list --repo "$GITHUB_REPOSITORY" --limit 500 --exclude-drafts \
  --json tagName --jq '.[].tagName' > "$tmp/published"
gh api "$api/release.yml/runs?per_page=50" --jq \
  '.workflow_runs[] | select(.status != "completed") | .head_branch | select(startswith("v"))' \
  > "$tmp/running"
runs=$(gh api "$api/ci.yml/runs?head_sha=$(git rev-parse HEAD)&per_page=1" --jq .total_count)
has_run=false
if [ "$runs" -gt 0 ]; then has_run=true; fi

cargo xtask nightly-pick --green "$tmp/green" --published "$tmp/published" \
  --running "$tmp/running" --head-has-run "$has_run" > "$tmp/pick"
cat "$tmp/pick" >> "$GITHUB_OUTPUT"
{
  echo "### Nightly pick"
  sed -n 's/^reason=//p' "$tmp/pick"
  sed -n 's/^note=\(..*\)/Note: \1./p' "$tmp/pick"
} >> "$GITHUB_STEP_SUMMARY"
rm -rf "$tmp"
