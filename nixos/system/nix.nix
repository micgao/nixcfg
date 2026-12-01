{
  nix = {
    settings = {
      experimental-features = [
        "nix-command"
        "flakes"
        "pipe-operators"
      ];
      use-xdg-base-directories = true;
      trusted-users = [ "root" ];
      # Lets Nix build for aarch64 at all. binfmt (below) makes the binaries
      # runnable; this makes Nix willing to try. Both are needed.
      extra-platforms = [ "aarch64-linux" ];
    };
    channel.enable = false;
  };
  boot.binfmt.emulatedSystems = [ "aarch64-linux" ];
}
