#!/usr/bin/env bash
# A checkpoint: Theos's version set, marked with a tag (v0.9) and pushed with it. Pushing the
# tag makes the pre-push hook (.githooks/pre-push) build the USB images, start them in the
# test machine and publish them as the GitHub release, named by the version. Between
# checkpoints, a push only builds the kernels and brings a plugged-in stick up to date.
#
#   tools/release.sh          release the version VERSION says now
#   tools/release.sh 0.10     set VERSION to 0.10 first (a commit of its own), then release it
#
# Theos shows its version and build number in Settings > About, the log and the crash screen
# ("0.9, build 1342"): the build number counts the commits, so it goes up at every push.
# If the release doesn't go through (a boot test fails), fix it and run this again: the tag is
# moved to the new commit if it was never pushed.
set -euo pipefail
cd "$(dirname "$0")/.."

[ "$(git rev-parse --abbrev-ref HEAD)" = main ] || { echo "release.sh: release from main" >&2; exit 1; }
git diff --quiet HEAD -- || { echo "release.sh: commit or stash your changes first" >&2; exit 1; }
if [ -n "${1:-}" ]; then
  [[ "$1" =~ ^[0-9]+(\.[0-9]+)*$ ]] || { echo "release.sh: a version is numbers with dots, like 0.10" >&2; exit 1; }
  if [ "$1" != "$(tr -d '[:space:]' < VERSION)" ]; then
    echo "$1" > VERSION
    git add VERSION
    git commit -q -m "Version $1"
  fi
fi
version=$(tr -d '[:space:]' < VERSION)
tag=v$version
if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
  if [ "$(git rev-parse "$tag^{commit}")" != "$(git rev-parse HEAD)" ]; then
    if git ls-remote --exit-code --tags origin "refs/tags/$tag" >/dev/null 2>&1; then
      echo "release.sh: $tag is already released (from another commit); give a new version: tools/release.sh <version>" >&2
      exit 1
    fi
    git tag -d "$tag" >/dev/null
    git tag -a "$tag" -m "Theos $version"
  fi
else
  git tag -a "$tag" -m "Theos $version"
fi
echo "release.sh: releasing Theos $version (build $(git rev-list --count HEAD)); the images take about 40 minutes"
git push origin main "$tag"
