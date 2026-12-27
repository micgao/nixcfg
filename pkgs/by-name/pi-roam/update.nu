#!/usr/bin/env nu
# Bump package.nix to the newest Pi Roam stable build on dl.earendil.com.

const manifest_url = "https://dl.earendil.com/pi-roam/stable/manifest.json"

def set-attr [name: string, value: string] {
  str replace -r ('(?m)^(\s*' + $name + '\s*=\s*)"[^"]*";') ('${1}"' + $value + '";')
}

def sri [hex: string] {
  nix hash convert --hash-algo sha256 --to sri $hex | str trim
}

def main [] {
  let pkg = $env.FILE_PWD | path join package.nix
  let src = open --raw $pkg
  let current = $src | parse -r '(?m)^\s*build\s*=\s*"(?<v>[^"]+)";' | get v.0

  let manifest = http get $manifest_url
  let build = $manifest.build

  if ($build | into int) <= ($current | into int) {
    print $"pi-roam is up to date \(($current)\)"
    return
  }

  let package = http get $"https://raw.githubusercontent.com/earendil-works/pi/($manifest.sha)/apps/roam/package.json"
  let version = $package.version
  let pi_roam = $manifest.pieces."pi-roam"
  let node = $manifest.pieces.node."linux-x64"
  let node_file = $node.file | str replace -r '\.tar\.gz$' ''
  let esbuild_version = $node_file | parse -r '-esbuild-(?<v>[0-9.]+)-' | get v.0
  let pi_env_version = $manifest.piEnv

  let hashes = ($manifest.pieces.piEnv
    | transpose system piece
    | sort-by system
    | each {|row| $"    ($row.system) = \"(sri $row.piece.sha256)\";" }
    | str join "\n")

  let updated = $src
    | set-attr version $version
    | set-attr build $build
    | set-attr nodeVersion $manifest.node
    | set-attr esbuildVersion $esbuild_version
    | set-attr piEnvVersion $pi_env_version
    | set-attr piRoamFile $pi_roam.file
    | set-attr piRoamHash (sri $pi_roam.sha256)
    | set-attr nodeFile $node_file
    | set-attr nodeHash (sri $node.sha256)
    | str replace -r '(?s)(  piEnvHashes = \{\n).*?(\n  \};)' ('${1}' + $hashes + '${2}')

  $updated | save -f $pkg

  print $"pi-roam: build ($current) -> ($build), version ($version)"
}
