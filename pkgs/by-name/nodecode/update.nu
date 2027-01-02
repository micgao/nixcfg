#!/usr/bin/env nu

const repo = "nodecode-ai/nodecode"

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

  let tag = http get --headers $headers $"($api)/releases/latest" | get tag_name
  let version = $tag | str replace -r '^v' ''

  let src = open --raw $pkg
  let current = $src | parse -r '(?m)^\s*version\s*=\s*"(?<v>[^"]+)";' | get v.0

  if not (is-newer $version $current) {
    print $"nodecode is up to date \(($current)\)"
    return
  }

  let asset = http get --headers $headers $"($api)/releases/tags/($tag)" | get assets
    | where name =~ '-x86_64-linux\.tar\.gz$'
    | get name | first
  let rev = $asset | parse -r '^nodecode-(?<rev>[0-9a-f]+)-x86_64-linux' | first | get rev

  let sha256 = http get --raw $"https://github.com/($repo)/releases/download/($tag)/($asset).sha256"
    | decode utf-8 | str trim | split row -r '\s+' | first
  let hash = nix hash convert --hash-algo sha256 --to sri $sha256 | str trim

  $src
  | set-attr version $version
  | set-attr rev $rev
  | set-attr hash $hash
  | save -f $pkg

  print $"nodecode: ($current) -> ($version)"
}
