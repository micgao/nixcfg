#!/usr/bin/env nu
# Bump package.nix to the newest magpie release on GitHub.

const repo = "yetone/magpie"

# "0.1.1825" -> {major minor patch} as ints, for numeric ordering.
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
  let flake = $env.FILE_PWD | path join .. .. .. | path expand
  let headers = if ($env.GITHUB_TOKEN? | is-not-empty) {
    [Authorization $"Bearer ($env.GITHUB_TOKEN)"]
  } else { [] }
  let api = $"https://api.github.com/repos/($repo)"

  let tag = http get --headers $headers $"($api)/releases/latest" | get tag_name
  let version = $tag | str replace -r '^v' ''

  let src = open --raw $pkg
  let current = $src | parse -r '(?m)^\s*version\s*=\s*"(?<v>[^"]+)";' | get v.0

  if not (is-newer $version $current) {
    print $"magpie is up to date \(($current)\)"
    return
  }

  # Resolve the tag to a commit; annotated tags point at a tag object first.
  mut obj = http get --headers $headers $"($api)/git/ref/tags/($tag)" | get object
  while $obj.type == "tag" {
    $obj = http get --headers $headers $obj.url | get object
  }
  let rev = $obj.sha

  let hash = nix flake prefetch --json $"github:($repo)/($rev)" | from json | get hash

  # Write everything but vendorHash, then let a failed build tell us the real one.
  $src
  | set-attr version $version
  | set-attr hash $hash
  | set-attr vendorHash ""
  | str replace -r '(?m)^(\s*rev\s*=\s*)"[^"]*";.*$' ('${1}"' + $rev + '"; # tag ' + $tag)
  | save -f $pkg

  let build = do { nix build $"($flake)#magpie" --no-link } | complete
  let got = $build.stderr | parse -r 'got:\s+(?<h>sha256-\S+)' | get h
  if ($got | is-empty) {
    $src | save -f $pkg
    error make { msg: $"could not determine vendorHash, package.nix restored:\n($build.stderr)" }
  }

  open --raw $pkg | set-attr vendorHash $got.0 | save -f $pkg

  print $"magpie: ($current) -> ($version)"
}
