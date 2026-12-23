{ inputs, pkgs, ... }:
{
  environment.systemPackages = [
    inputs.rex-rune.packages.${pkgs.stdenv.hostPlatform.system}.default
  ];

  services.rex.loginServer = {
    enable = true;
    socketActivation = true;
    tailscaleServe.enable = true;
    accounts.micgao.principals = [ "tailscale:micgao1@gmail.com" ];
  };
}
