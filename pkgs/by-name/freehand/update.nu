#!/usr/bin/env nu

const repo = "microsoft/FreeHand"

def ver-key [v: string] {
  $v | parse -r '^(?<major>\d+)\.(?<minor>\d+)\.(?<patch>\d+)' | first | into int major minor patch
}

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

  let tag = http get --headers $headers $"($api)/releases?per_page=1" | first | get tag_name
  let version = $tag | str replace -r '^v' ''

  let src = open --raw $pkg
  let current = $src | parse -r '(?m)^\s*version\s*=\s*"(?<v>[^"]+)";' | get v.0

  if not (is-newer $version $current) {
    print $"freehand is up to date \(($current)\)"
    return
  }

  mut obj = http get --headers $headers $"($api)/git/ref/tags/($tag)" | get object
  while $obj.type == "tag" {
    $obj = http get --headers $headers $obj.url | get object
  }
  let rev = $obj.sha

  let hash = nix flake prefetch --json $"github:($repo)/($rev)" | from json | get hash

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
