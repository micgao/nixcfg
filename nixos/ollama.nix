{ lib, pkgs, ... }:
let
  package = pkgs.ollama-cuda;
  host = "127.0.0.1";
  port = 11434;
in
{
  environment.systemPackages = [ package ];

  # see docs/features.md#ollama
  systemd.user.services.ollama = {
    description = "Ollama server for local LLMs";
    after = [ "network.target" ];
    # wantedBy = [ "default.target" ];
    environment = {
      OLLAMA_HOST = "${host}:${toString port}";
      # OLLAMA_CONTEXT_LENGTH = "65536";
    };
    serviceConfig = {
      ExecStart = "${lib.getExe package} serve";
      Restart = "on-failure";
    };
  };
}
