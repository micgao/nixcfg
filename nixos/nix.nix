{
  nix = {
    settings = {
      auto-optimise-store = true;
      experimental-features = [ "nix-command" "flakes" ];
      use-xdg-base-directories = true;
      trusted-users = [ "root" ];
      build-dir = "/scratch/builds";
    };
    channel.enable = false;
  };
  systemd.services.nix-daemon.unitConfig.WantsMountsFor = [ "/scratch/builds" ];
}
