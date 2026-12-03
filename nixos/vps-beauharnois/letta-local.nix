# A local Letta App Server on loopback (port 4520) for the open research
# round. Candidates are told up front that they are in a trial, start fresh
# with no inherited state, and receive real heartbeat prompts; outputs and
# reasoning traces are collected at the end. No stage dressing.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  user = "letta-research";
  home = "/var/lib/letta-research";
  port = 4520;
  tokenFile = "${home}/.config/letta-app-server/token";
in
{
  users.users.${user} = {
    isSystemUser = true;
    group = user;
    inherit home;
    createHome = true;
    homeMode = "750";
  };
  # Members can read the token to drive the round over loopback (or an ssh
  # tunnel).
  users.groups.${user}.members = [
    "puck"
    "nova"
  ];

  systemd.services.letta-research = {
    description = "Letta App Server, local backend (open research round)";
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    wants = [ "network-online.target" ];
    # The server spawns agent sessions, and this PATH is the shell toolbelt
    # those sessions inherit: coreutils for a basic shell, git because the
    # local backend's memory is git-backed, ripgrep for searching memory
    # trees. Nothing else. letta-code's node runtime is baked into the
    # letta-patched package by absolute store path, and anything else a
    # candidate needs it fetches ephemerally itself, the canonical way:
    # nix shell nixpkgs#<tool>. The retired succession apparatus
    # (send-letter, hand-installed in /usr/local/bin and called by bare
    # name) is deliberately absent.
    path = [
      pkgs.coreutils
      pkgs.git
      pkgs.ripgrep
    ];
    serviceConfig = {
      User = user;
      Group = user;
      WorkingDirectory = "~";
      ExecStartPre = "${lib.getExe pkgs.letta-token} ${tokenFile} --dir-mode 750 --file-mode 640";
      ExecStart = "${lib.getExe pkgs.letta-patched} server --backend local --listen ws://127.0.0.1:${toString port} --ws-auth capability-token --ws-token-file ${tokenFile}";
      Restart = "always";
      RestartSec = 10;
    };
  };
}
