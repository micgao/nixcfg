{ inputs, pkgs, ... }:
{
  imports = [ inputs.colibri-bridge.nixosModules.default ];

  sops.secrets."colibri-bridge/tokens-slork" = {
    key = "tokens-slork";
    sopsFile = ../../secrets/colibri-bridge.yaml;
    path = "/persist/var/lib/colibri-bridge/tokens-slork.json";
    owner = "micgao";
    mode = "0600";
  };
  sops.secrets."colibri-bridge/tokens-puck" = {
    key = "tokens-puck";
    sopsFile = ../../secrets/colibri-bridge.yaml;
    path = "/persist/var/lib/colibri-bridge/tokens-puck.json";
    owner = "micgao";
    mode = "0600";
  };

  services.colibri-bridge = {
    enable = true;
    package = inputs.colibri-bridge.packages.${pkgs.stdenv.hostPlatform.system}.default;
  };
}
