# See docs/features.md#hermes-agent
{
  inputs,
  lib,
  pkgs,
  ...
}:
let
  stamp = lib.importJSON ./hermes-agent-version.json;
in
{
  imports = [ ./modules/hermes-agent.nix ];

  services.hermes-agent = {
    enable = true;
    user = "micgao";
    package =
      lib.warnIf (stamp.rev != inputs.hermes-agent.rev)
        "hermes-agent-version.json is for ${stamp.rev}, not the locked ${inputs.hermes-agent.rev}; run nixos/hermes-agent-version.sh"
        (
          inputs.hermes-agent.packages.${pkgs.stdenv.hostPlatform.system}.default.override {
            inherit (stamp) version distance;
          }
        );
    gateway.enable = true;
    backend.mode = "dashboard";
    generateSessionToken = true;
    desktop.enable = true;
    settings = {
      # model = {
      #   provider = "custom";
      #   base_url = "http://127.0.0.1:11434/v1";
      #   default = "qwen3-coder:30b";
      #   context_length = 65536;
      # };
      toolsets = [ "all" ];
    };
  };

  systemd.user.services = {
    hermes-agent.wants = [ "ollama.service" ];
    hermes-agent.after = [ "ollama.service" ];
    hermes-backend.wants = [ "ollama.service" ];
    hermes-backend.after = [ "ollama.service" ];
  };
}
