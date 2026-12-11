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
    };
    channel.enable = false;
  };
}
