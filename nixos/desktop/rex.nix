{ ... }:
{
  services.rex.loginServer = {
    enable = true;
    tailscaleServe.enable = true;
    accounts.micgao.principals = [ "peer:1000" ];
    accounts.puck.principals = [
      "peer:1000"
      "identified"
    ];
    tailscaleServe.enable = true;
    defaults = {
      "peer:1000" = "micgao";
    };
  };
}
