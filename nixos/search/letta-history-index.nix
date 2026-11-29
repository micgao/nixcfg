{
  inputs,
  pkgs,
  config,
  ...
}:
let
  system = pkgs.stdenv.hostPlatform.system;

  # Exports Letta conversation transcripts to per-day Markdown under
  # ~/.letta/search/history/, then re-indexes and re-embeds them with qmd.
  # Without this timer the QMD `history` collection silently freezes and
  # searches return only the days it last saw.
  #
  # The payload (refresh.sh + exporter + sources) lives in ./payload and is
  # realized into the store here, rather than being fetched from a home path
  # at run time: a store path cannot go missing under it.

  payload = pkgs.runCommand "letta-history-search" { } ''
    mkdir -p $out
    cp ${./payload/letta-history-export.py} $out/letta-history-export.py
    cp ${./payload/history-sources.json} $out/history-sources.json
    install -m 755 ${./payload/refresh.sh} $out/refresh.sh
  '';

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
  # The index runs as a micgao *user* unit, so a boot needs micgao's linger;
  # it is set here because this is the unit that depends on it. /var/lib/systemd/linger
  # is not in the persist list — without this line a reboot silently stops
  # the house history index until someone runs loginctl by hand.
  users.users.micgao.linger = true;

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
      ExecStart = "${payload}/refresh.sh";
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
