# A local Letta App Server on loopback (port 4520): the test backend after
# the candidate apparatus was retired. Declared here so each redeploy gives
# the same environment.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  user = "letta-local";
  home = "/var/lib/letta-local";
  port = 4520;
  tokenFile = "${home}/.config/letta-app-server/token";
  token = pkgs.writeShellScript "letta-local-token" ''
    set -eu
    export PATH=${lib.makeBinPath [ pkgs.coreutils ]}
    umask 027
    dir=${builtins.dirOf tokenFile}
    mkdir -p "$dir"
    chmod 750 "$dir"
    if [ ! -s ${tokenFile} ]; then
      tmp=$(mktemp "$dir/.token.XXXXXX")
      head -c 32 /dev/urandom | base64 | tr -d '\n=' > "$tmp"
      mv "$tmp" ${tokenFile}
    fi
    chmod 640 ${tokenFile}
  '';
in
{
  users.users.${user} = {
    isSystemUser = true;
    group = user;
    inherit home;
    createHome = true;
    homeMode = "750";
  };
  # Members can read the token to drive tests over loopback (or an ssh tunnel).
  users.groups.${user}.members = [
    "puck"
    "nova"
  ];

  systemd.services.letta-local = {
    description = "Letta App Server, local backend (succession test backend)";
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    wants = [ "network-online.target" ];
    path = [
      "${pkgs.coreutils}/bin"
      pkgs.git
      pkgs.nodejs_22
      pkgs.jq
      pkgs.ripgrep
      pkgs.fd
      # /usr/local/bin: send-letter is installed there by hand and called by
      # bare name; the candidate's shell PATH is this service's PATH.
      "/usr/local/bin"
    ];
    serviceConfig = {
      User = user;
      Group = user;
      WorkingDirectory = "~";
      ExecStartPre = "${token}";
      ExecStart = "${lib.getExe pkgs.letta-patched} server --backend local --listen ws://127.0.0.1:${toString port} --ws-auth capability-token --ws-token-file ${tokenFile}";
      Restart = "always";
      RestartSec = 10;
    };
  };
}
