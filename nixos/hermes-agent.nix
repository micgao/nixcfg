# See docs/features.md#hermes-agent
{ ... }:
{
  imports = [ ./modules/hermes-agent.nix ];

  services.hermes-agent = {
    enable = true;
    user = "micgao";
    gateway.enable = true;
    backend.mode = "dashboard";
    generateSessionToken = true;
    desktop.enable = true;
    settings = {
    };
  };

  systemd.user.services = {
    hermes-agent.wants = [ "ollama.service" ];
    hermes-agent.after = [ "ollama.service" ];
    hermes-backend.wants = [ "ollama.service" ];
    hermes-backend.after = [ "ollama.service" ];
  };
}
