#!/usr/bin/env bash
# The macOS packages of a nightly, as far as they can be had (#278). macOS is
# best effort: its build is a run of its own (macos.yml), and this waits for
# it a limited time, and starts it again when GitHub had no runner for it.
# Always succeeds. Puts the packages in ./dist and writes
# found=true|false to $GITHUB_OUTPUT.
#
#   wait-macos.sh <tag>
#
# MACOS_WAIT_SECONDS (3600) and MACOS_POLL_SECONDS (60) set the waiting.
set -uo pipefail

tag=$1
run="$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"
wait_for=${MACOS_WAIT_SECONDS:-3600}
poll=${MACOS_POLL_SECONDS:-60}
found=false
id=
state=
try=0
end=$((SECONDS + wait_for))

# GitHub cancels a job that gets no runner in about 15 minutes, so a cancelled
# run is started again while there is time (#282). A failed one is not.
while [ "$SECONDS" -lt "$end" ]; do
  try=$((try + 1))
  request="$run-$try"
  id=
  state=
  gh workflow run macos.yml --repo "$GITHUB_REPOSITORY" --ref "$tag" -f request="$request" || break
  while [ "$SECONDS" -lt "$end" ]; do
    sleep "$poll"
    line=$(gh run list --repo "$GITHUB_REPOSITORY" --workflow macos.yml --limit 30 \
      --json databaseId,displayTitle,status,conclusion --jq \
      ".[] | select(.displayTitle == \"macOS packages $request\") | \"\(.databaseId) \(.status) \(.conclusion)\"") ||
      continue
    [ -n "$line" ] || continue
    read -r id status conclusion <<< "$line"
    if [ "$status" = "completed" ]; then
      state=${conclusion:-unknown}
      break
    fi
  done
  [ "$state" = "cancelled" ] || break
  echo "macOS run $id was cancelled (attempt $try)."
done

if [ "$state" = "success" ]; then
  if gh run download "$id" --repo "$GITHUB_REPOSITORY" --name dist-macos --dir dist; then
    found=true
  fi
elif [ -z "$state" ] && [ -n "$id" ]; then
  # Too late for this release: do not leave it waiting for a runner.
  gh run cancel "$id" --repo "$GITHUB_REPOSITORY" || true
fi

echo "found=$found" >> "$GITHUB_OUTPUT"
if [ "$found" = "true" ]; then
  echo "macOS packages: taken from run $id." >> "$GITHUB_STEP_SUMMARY"
else
  echo "macOS packages: none (${state:-not ready in time}); the release goes ahead without them." >> "$GITHUB_STEP_SUMMARY"
fi
exit 0
