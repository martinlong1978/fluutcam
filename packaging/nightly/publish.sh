#!/usr/bin/env bash
# Checks the draft of a nightly release as users would get it, then publishes
# it (#278). Any failed check leaves the draft unpublished.
#
#   publish.sh <version> <macos: true|false>
#
# Needs minisign. Run in a checkout of the tag.
set -euo pipefail

version=$1
macos=$2
tag="v$version"
tmp=$(mktemp -d)

gh release download "$tag" --repo "$GITHUB_REPOSITORY" --dir "$tmp/dist"
cargo xtask release-check --dir "$tmp/dist" --version "$version" --macos "$macos"
for list in releases.json releases-beta.json SHA256SUMS; do
  [ -f "$tmp/dist/$list" ] || continue
  minisign -V -p packaging/minisign.pub -m "$tmp/dist/$list" -x "$tmp/dist/$list.minisig"
done

# The notes are there: the first line of ours is in the text of the release.
cargo xtask release-notes --version "$version" --out "$tmp/notes.md"
gh release view "$tag" --repo "$GITHUB_REPOSITORY" --json body --jq .body | tr -d '\r' > "$tmp/body.md"
first=$(grep -m 1 . "$tmp/notes.md")
if ! grep -qxF -- "$first" "$tmp/body.md"; then
  echo "::error::the draft of $tag has no release notes"
  exit 1
fi

# Betas are "Latest" until the first stable release, and pre-releases after it.
stable=$(gh release list --repo "$GITHUB_REPOSITORY" --limit 500 --exclude-drafts \
  --exclude-pre-releases --json tagName --jq \
  '[.[].tagName | select(test("^v[0-9]+[.][0-9]+[.][0-9]+$"))] | length')
if [ "$stable" -eq 0 ]; then
  flags=(--prerelease=false --latest)
else
  flags=(--prerelease --latest=false)
fi
gh release edit "$tag" --repo "$GITHUB_REPOSITORY" --draft=false "${flags[@]}"
echo "Published $tag." >> "$GITHUB_STEP_SUMMARY"
rm -rf "$tmp"
