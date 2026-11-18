#!/usr/bin/env nix-shell
#!nix-shell -i bash -p curl jq coreutils nix
# Bump package.nix to the newest commit on the SDK's main branch.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")"

rev=$(curl -fsSL https://api.github.com/repos/facebookincubator/muse-gadget-sdk/commits/main |
  jq -r '.sha')
current=$(sed -n 's/^    rev = "\(.*\)";/\1/p' package.nix)
if [[ "$rev" == "$current" ]]; then
  echo "musegadget is up to date ($current)"
  exit 0
fi

# fetchFromGitHub's hash is the SRI hash of the codeload tarball.
sha256=$(curl -fsSL "https://codeload.github.com/facebookincubator/muse-gadget-sdk/tar.gz/$rev" |
  sha256sum | cut -d' ' -f1)
hash=$(nix hash convert --hash-algo sha256 --to sri "$sha256")
date=$(curl -fsSL "https://api.github.com/repos/facebookincubator/muse-gadget-sdk/commits/$rev" |
  jq -r '.commit.committer.date[0:10]')

sed -i \
  -e "s|^  version = \".*\";|  version = \"0.1.0-unstable-$date\";|" \
  -e "s|^    rev = \".*\";|    rev = \"$rev\";|" \
  -e "s|^    hash = \".*\";|    hash = \"$hash\";|" \
  package.nix
echo "musegadget: $current -> $rev ($date)"
