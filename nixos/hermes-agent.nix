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
