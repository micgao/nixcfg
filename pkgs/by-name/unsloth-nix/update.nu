#!/usr/bin/env nu
# Bump package.nix to the newest Unsloth Desktop release on GitHub.

const repo = "unslothai/unsloth"
const asset = "Unsloth-Desktop-Ubuntu.deb"

# "0.1.908-beta" -> {major minor patch} as ints, for numeric ordering.
def ver-key [v: string] {
  $v | parse -r '^(?<major>\d+)\.(?<minor>\d+)\.(?<patch>\d+)' | first | into int major minor patch
}

# True if version a is strictly newer than version b.
def is-newer [a: string, b: string] {
  let diff = ver-key $a | values | zip (ver-key $b | values) | where {|p| $p.0 != $p.1 }
  ($diff | is-not-empty) and ($diff.0.0 > $diff.0.1)
}

def main [] {
  let pkg = $env.FILE_PWD | path join package.nix
  let headers = if ($env.GITHUB_TOKEN? | is-not-empty) {
    [Authorization $"Bearer ($env.GITHUB_TOKEN)"]
  } else { [] }

  # The repo also publishes non-desktop releases (wheels, Windows builds), so
  # keep only v-tagged releases that actually ship the Linux .deb.
  let latest = http get --headers $headers $"https://api.github.com/repos/($repo)/releases?per_page=100"
    | where draft == false and tag_name =~ '^v\d'
    | where {|r| $r.assets | where name == $asset | is-not-empty }
    | each {|r|
        let a = $r.assets | where name == $asset | first
        let version = $r.tag_name | str substring 1..
        { version: $version, url: $a.browser_download_url, digest: $a.digest? } | merge (ver-key $version)
      }
    | sort-by major minor patch
    | last

  let src = open --raw $pkg
  let current = $src | parse -r '(?m)^\s*version\s*=\s*"(?<v>[^"]+)";' | get v.0

  if not (is-newer $latest.version $current) {
    print $"unsloth-desktop is up to date \(($current)\)"
    return
  }

  # GitHub publishes a sha256 digest per asset; only download if it's missing.
  let hash = if ($latest.digest | is-not-empty) {
    nix hash convert --hash-algo sha256 --to sri ($latest.digest | str replace 'sha256:' '')
  } else {
    nix hash convert --hash-algo sha256 --to sri (nix-prefetch-url $latest.url | str trim)
  } | str trim

  $src
  | str replace -r '(?m)^(\s*version\s*=\s*)"[^"]*";' ('${1}"' + $latest.version + '";')
  | str replace -r '(?m)^(\s*hash\s*=\s*)"[^"]*";' ('${1}"' + $hash + '";')
  | save -f $pkg

  print $"unsloth-desktop: ($current) -> ($latest.version)"
}
