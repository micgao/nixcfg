# See docs/features.md#hermes-agent
{ ... }:
{
  imports = [ ./modules/hermes-agent.nix ];

  services.hermes-agent = {
    enable = true;
    user = "micgao";
    gateway.enable = true;
    backend.mode = "dashboard";
    settings = {
      model = {
        provider = "custom";
        base_url = "http://127.0.0.1:11434/v1";
        default = "qwen3-coder:30b";
        context_length = 65536;
      };
      toolsets = [ "all" ];
    };
  };
}
