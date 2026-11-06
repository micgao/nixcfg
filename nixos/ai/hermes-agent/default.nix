# See docs/features.md#hermes-agent
{
  inputs,
  lib,
  pkgs,
  ...
}:
let
  input = inputs.hermes-agent;
  stamp = lib.importJSON ./version.json;
  ollama = [ "ollama.service" ];
in
{
  imports = [ ../../modules/hermes-agent.nix ];

  services.hermes-agent = {
    enable = true;
    user = "micgao";
    package =
      lib.warnIf (stamp.rev != input.rev)
        "hermes-agent version.json is for ${stamp.rev}, not the locked ${input.rev}; run nixos/ai/hermes-agent/update.sh"
        (
          input.packages.${pkgs.stdenv.hostPlatform.system}.default.override {
            inherit (stamp) version distance;
          }
        );
    gateway.enable = true;
    backend.mode = "dashboard";
    generateSessionToken = true;
    desktop.enable = true;
  };

  systemd.user.services = lib.genAttrs [ "hermes-agent" "hermes-backend" ] (_: {
    wants = ollama;
    after = ollama;
  });
}
