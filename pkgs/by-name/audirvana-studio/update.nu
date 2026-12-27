#!/usr/bin/env nu
# Bump package.nix to the newest audirvana-studio in Audirvana's apt repo.

const index = "https://audirvana.com/delivery/linux/apt-repo/dists/stable/non-free/binary-amd64/Packages"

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
  let src = open --raw $pkg
  let current = $src | parse -r '(?m)^\s*version\s*=\s*"(?<v>[^"]+)";' | get v.0

  let best = http get $index
    | split row "\n\n"
    | where { |s| $s | str contains "Package: audirvana-studio" }
    | each { |s|
      {
        version: ($s | parse -r '(?m)^Version: (?<x>\S+)' | get x.0),
        sha256: ($s | parse -r '(?m)^SHA256: (?<x>\S+)' | get x.0),
      }
    }
    | reduce -f { version: "0.0.0", sha256: "" } { |it, acc|
      if (is-newer $it.version $acc.version) { $it } else { $acc }
    }

  if not (is-newer $best.version $current) {
    print $"audirvana-studio is up to date \(($current)\)"
    return
  }

  let hash = nix hash convert --hash-algo sha256 --to sri $best.sha256 | str trim
  $src
  | set-attr version $best.version
  | set-attr hash $hash
  | save -f $pkg

  print $"audirvana-studio: ($current) -> ($best.version)"
}
