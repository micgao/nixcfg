{
  lib,
  rustPlatform,
  sqlite,
}:

rustPlatform.buildRustPackage {
  pname = "tally";
  version = "0.1.0-unstable-2026-12-16";

  src = ./source;

  cargoLock.lockFile = ./source/Cargo.lock;

  buildInputs = [ sqlite ];

  meta = {
    description = "Tally, the household correspondence relay: dispatcher, spare, mailbox broker, resident gates, gadget bridge and host daemon";
    platforms = lib.platforms.linux;
  };
}
