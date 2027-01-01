#!/usr/bin/env bash
# Tags the commit the nightly chose and starts release.yml on the tag (#278).
# A tag pushed with GITHUB_TOKEN starts no workflow, so it is started by hand;
# the run then sees the tag as its ref. Safe to run again: a tag that stands
# on the same commit is kept.
#
#   start-release.sh <version> <commit>
set -euo pipefail

tag="v$1"
sha=$2
git fetch --quiet --force --tags origin
if there=$(git rev-parse -q --verify "refs/tags/$tag^{commit}"); then
  if [ "$there" != "$sha" ]; then
    echo "::error::$tag stands on $there, not on $sha"
    exit 1
  fi
else
  # The message marks the tag as the nightly's own (xtask nightly.rs).
  git -c user.name="github-actions[bot]" \
    -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
    tag -a "$tag" "$sha" -m "Nightly beta $tag"
  git push origin "refs/tags/$tag"
  echo "Tagged $tag on $sha." >> "$GITHUB_STEP_SUMMARY"
fi
gh workflow run release.yml --repo "$GITHUB_REPOSITORY" --ref "$tag" -f publish=true
echo "Started the release of $tag; its run publishes it." >> "$GITHUB_STEP_SUMMARY"
