{
  nix = {
    settings = {
      experimental-features = [
        "nix-command"
        "flakes"
      ];
      use-xdg-base-directories = true;
      trusted-users = [ "root" ];
      # Lets Nix build for aarch64 at all. binfmt (below) makes the binaries
      # runnable; this makes Nix willing to try. Both are needed.
      extra-platforms = [ "aarch64-linux" ];
    };
    channel.enable = false;
  };

  # Build aarch64 closures on the desktop instead of on the Pi. The Pi has 1.8 GB
  # of RAM and a small tmpfs, so `--build-on remote` means compiling there, which
  # it cannot practically do.
  #
  # This was added on 2026-11-05, used that night, and then lost: it lived in
  # commit 2e909cd, which never reached main, and by 2026-11-08 a Pi image could
  # not be rebuilt on this machine at all. That is why the SSD ended up carrying a
  # hand-spliced image instead of a built one — see projects/pi-boot in memory.
  # Declared here so it cannot quietly go missing again.
  #
  # systemd-binfmt starts on `switch`, so no reboot is needed. Check it with:
  #   ls /proc/sys/fs/binfmt_misc/qemu-aarch64
  #
  # WARNING: emulated kernel builds are memory-hungry and large builds have taken
  # this desktop down before (14 GB total). Cap them — `--max-jobs 2` or
  # `--cores 2` roughly halves peak memory at the cost of wall-clock.
  boot.binfmt.emulatedSystems = [ "aarch64-linux" ];
}
