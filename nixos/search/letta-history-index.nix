{
  inputs,
  pkgs,
  ...
}:
let
  system = pkgs.stdenv.hostPlatform.system;

  # Exports Letta conversation transcripts to per-day Markdown under
  # ~/.letta/search/history/, then re-indexes and re-embeds them with qmd.
  # Without this timer the QMD `history` collection silently freezes and
  # searches return only the days it last saw.
  #
  # `letta` is resolved at wake time from the user profile rather than pinned
  # here: letta-code is installed by a separate override and its store path
  # changes on every version bump, which would otherwise pin this unit to an
  # old build.
  letta = pkgs.writeShellScriptBin "letta" ''
    for candidate in "$HOME/.nix-profile/bin/letta" \
                     /run/current-system/sw/bin/letta \
                     /etc/profiles/per-user/"$USER"/bin/letta; do
      if [ -x "$candidate" ]; then exec "$candidate" "$@"; fi
    done
    echo "letta not found on the user profile" >&2
    exit 127
  '';
in
{
  systemd.user.services.letta-history-index = {
    description = "Export Letta history and refresh QMD index";
    path = [
      pkgs.bash
      pkgs.python3
      pkgs.coreutils
      inputs.llm-agents.packages.${system}.qmd
      letta
    ];
    serviceConfig = {
      Type = "oneshot";
      ExecStart = "${pkgs.bash}/bin/bash %h/.letta/search/refresh.sh";
      Nice = 10;
    };
  };

  systemd.user.timers.letta-history-index = {
    wantedBy = [ "timers.target" ];
    timerConfig = {
      OnBootSec = "5min";
      OnUnitActiveSec = "30min";
      Persistent = true;
    };
  };
}
