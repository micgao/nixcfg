#!/usr/bin/env nu
# Bump package.nix to the newest freehand release on GitHub, and follow the
# anthropic SDK pin that upstream's uv.lock declares at that release.

const repo = "microsoft/FreeHand"

# "0.1.5" -> {major minor patch} as ints, for numeric ordering.
def ver-key [v: string] {
  $v | parse -r '^(?<major>\d+)\.(?<minor>\d+)\.(?<patch>\d+)' | first | into int major minor patch
}

# True if version a is strictly newer than version b.
def is-newer [a: string, b: string] {
  let diff = ver-key $a | values | zip (ver-key $b | values) | where {|p| $p.0 != $p.1 }
  ($diff | is-not-empty) and ($diff.0.0 > $diff.0.1)
}

def set-attr [name: string, value: string] {
  str replace -r ('(?m)^(\s*' + $name + '\s*=\s*)"[^"]*";') ('${1}"' + $value + '";')
}

def main [] {
  let pkg = $env.FILE_PWD | path join package.nix
  let headers = if ($env.GITHUB_TOKEN? | is-not-empty) {
    [Authorization $"Bearer ($env.GITHUB_TOKEN)"]
  } else { [] }
  let api = $"https://api.github.com/repos/($repo)"

  # Every release so far is marked prerelease, so /releases/latest 404s;
  # the newest entry comes first.
  let tag = http get --headers $headers $"($api)/releases?per_page=1" | first | get tag_name
  let version = $tag | str replace -r '^v' ''

  let src = open --raw $pkg
  let current = $src | parse -r '(?m)^\s*version\s*=\s*"(?<v>[^"]+)";' | get v.0

  if not (is-newer $version $current) {
    print $"freehand is up to date \(($current)\)"
    return
  }

  # Resolve the tag to a commit; annotated tags point at a tag object first.
  mut obj = http get --headers $headers $"($api)/git/ref/tags/($tag)" | get object
  while $obj.type == "tag" {
    $obj = http get --headers $headers $obj.url | get object
  }
  let rev = $obj.sha

  let hash = nix flake prefetch --json $"github:($repo)/($rev)" | from json | get hash

  # The anthropic pin follows the version in uv.lock at that commit.
  let lock = http get $"https://raw.githubusercontent.com/($repo)/($rev)/uv.lock"
  let anthropic = $lock
    | split row "[[package]]"
    | parse -r '^\s*name = "(?<name>[^"]+)"\s+version = "(?<version>[^"]+)"'
    | where name == "anthropic"
    | get version
    | first
  let anthropic_hash = nix flake prefetch --json $"github:anthropics/anthropic-sdk-python/v($anthropic)" | from json | get hash

  $src
  | set-attr version $version
  | set-attr hash $hash
  | set-attr anthropicVersion $anthropic
  | set-attr anthropicHash $anthropic_hash
  | str replace -r '(?m)^(\s*rev\s*=\s*)"[^"]*";.*$' ('${1}"' + $rev + '"; # tag ' + $tag)
  | save -f $pkg

  print $"freehand: ($current) -> ($version), anthropic ($anthropic)"
}
