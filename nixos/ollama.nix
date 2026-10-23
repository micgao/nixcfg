{ lib, pkgs, ... }:
let
  package = pkgs.ollama-cuda;
  host = "127.0.0.1";
  port = 11434;
in
{
  environment.systemPackages = [ package ];

  systemd.user.services.ollama = {
    description = "Ollama server for local LLMs";
    environment = {
      OLLAMA_HOST = "${host}:${toString port}";
      OLLAMA_CONTEXT_LENGTH = "65536";
    };
    serviceConfig = {
      ExecStart = "${lib.getExe package} serve";
      Restart = "on-failure";
    };
  };
}
