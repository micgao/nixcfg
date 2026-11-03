#!/usr/bin/env nix-shell
#!nix-shell -i bash -p curl jq git coreutils
# Write the release Hermes' locked rev descends from to hermes-agent-version.json.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")"

repo=NousResearch/hermes-agent
rev=$(jq -r '.nodes["hermes-agent"].locked.rev' ../../flake.lock)

# Upstream's STABLE_TAG_RE: semver only, no CalVer (v2026.M.D) or +canary tags.
mapfile -t tags < <(
  git ls-remote --tags --refs "https://github.com/$repo" |
    sed 's|.*refs/tags/||' |
    grep -E '^v(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' |
    sort -V -r | head -n5
)

for tag in "${tags[@]}"; do
  read -r status distance < <(
    curl -fsSL "https://api.github.com/repos/$repo/compare/$tag...$rev" |
      jq -r '"\(.status) \(.ahead_by)"'
  )
  if [[ "$status" == ahead || "$status" == identical ]]; then
    version=${tag#v}
    break
  fi
done

if [[ -z "${version:-}" ]]; then
  echo "no stable tag among ${tags[*]} is an ancestor of $rev" >&2
  exit 1
fi

current=$(jq -r '"\(.version)+\(.distance) (\(.rev[:7]))"' hermes-agent-version.json 2>/dev/null || echo none)
new="$version+$distance (${rev:0:7})"
if [[ "$new" == "$current" ]]; then
  echo "hermes-agent-version.json is up to date ($current)"
  exit 0
fi

jq -n --arg rev "$rev" --arg version "$version" --argjson distance "$distance" \
  '{ rev: $rev, version: $version, distance: $distance }' >hermes-agent-version.json
echo "hermes-agent: $current -> $new"
