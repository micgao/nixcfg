{
  lib,
  rustPlatform,
  sqlite,
}:

rustPlatform.buildRustPackage {
  pname = "tally";
  version = "0.1.0-unstable-2026-12-16";

  # The source is vendored into ./source (a snapshot of the relay-prod
  # workspace at commit 02dbd42: the production build, the failback repair,
  # and nothing else). Vendoring, rather than a flake input or a path
  # outside this repo, keeps the nixcfg build self-contained: Gradient CI
  # builds this repo from a clean checkout, so the relay source has to live
  # inside it. The development home of the code stays the relay-prod repo;
  # a release is vendored by replacing ./source with the new tree (minus
  # target/ and .cargo-home/) in the same commit that needs it.
  #
  # The snapshot is exactly what the build needs: the workspace manifests,
  # crates/, charter/ and design.md (relay-core embeds the charter and the
  # design at compile time via include_str!).
  src = ./source;

  # All dependencies come from crates.io per the workspace lockfile, and
  # no cargoHash is needed with a lockfile. The one native link is
  # sqlite: the workspace declares rusqlite's bundled feature (and the
  # hand builds on XDDD did compile the amalgamation), but under
  # buildRustPackage the sys crate resolves to -lsqlite3 instead, so
  # the system sqlite is a build input and the binaries link it from
  # the store.
  cargoLock.lockFile = ./source/Cargo.lock;

  buildInputs = [ sqlite ];

  meta = {
    description = "Tally, the household correspondence relay: dispatcher, spare, mailbox broker, resident gates, gadget bridge and host daemon";
    platforms = lib.platforms.linux;
  };
}
