#!/usr/bin/env nix-shell
#!nix-shell -i bash -p git jq coreutils
# Stamp version.json with the release Hermes' locked rev descends from.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")"

rev=$(jq -r '.nodes["hermes-agent"].locked.rev' ../../../flake.lock)

repo=$(mktemp -d)
trap 'rm -rf "$repo"' EXIT
git clone --quiet --bare --filter=tree:0 https://github.com/NousResearch/hermes-agent "$repo"

# Upstream's STABLE_TAG_RE: semver only, no CalVer (v2026.M.D) or +canary tags.
described=$(git -C "$repo" describe --tags --long --abbrev=7 \
  --match 'v[0-9]*' --exclude 'v[0-9][0-9][0-9][0-9]*' --exclude '*[!0-9.v]*' "$rev")
# v0.23.0-134-g74915d7 -> 0.23.0 134
read -r version distance < <(sed -E 's/^v(.*)-([0-9]+)-g[0-9a-f]+$/\1 \2/' <<<"$described")

current=$(jq -r '"\(.version)+\(.distance) (\(.rev[:7]))"' version.json 2>/dev/null || echo none)
new="$version+$distance (${rev:0:7})"
if [[ "$new" == "$current" ]]; then
  echo "hermes-agent is up to date ($current)"
  exit 0
fi

jq -n --arg rev "$rev" --arg version "$version" --argjson distance "$distance" \
  '{ rev: $rev, version: $version, distance: $distance }' >version.json
echo "hermes-agent: $current -> $new"
