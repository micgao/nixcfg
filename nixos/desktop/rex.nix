{ inputs, pkgs, ... }:
{
  services.rex.loginServer = {
    enable = true;
    socketActivation = true;
    tailscaleServe.enable = true;
    accounts.micgao.principals = [ "tailscale:micgao1@gmail.com" ];
  };
}
