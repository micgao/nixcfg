{
  inputs,
  pkgs,
  config,
  ...
}:
let
  system = pkgs.stdenv.hostPlatform.system;

  # Exports Letta conversation transcripts to per-day Markdown under
  # /persist/letta-household/.letta/search/history/, then re-indexes and
  # re-embeds them with qmd. Without this timer the QMD `history` collection
  # silently freezes and searches return only the days it last saw.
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
  # A system unit running as micgao, so no linger is needed (systemd sets
  # HOME=/home/micgao for User= services). It reads the household letta state
  # at /persist/letta-household/.letta: absolute paths in history-sources.json
  # for the files it reads directly, and the exporter passes
  # letta_home as HOME to the letta CLI it pages for conversations. The qmd
  # collection registry stays in micgao's home (~/.config/qmd); its roots must
  # name the same /persist/letta-household paths.
  systemd.services.letta-history-index = {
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
      User = "micgao";
      # The refresh script must run from Puck's memfs checkout root so its qmd
      # calls resolve the seat-local .qmd index (the one memfs_search reads via
      # cwd-walking) rather than the shared default at ~/.cache/qmd — a writer
      # that feeds an index nobody reads leaves the searched one silently
      # stale. The script cds to the same root itself and asserts the Index:
      # line, so this setting and the script cannot drift apart unnoticed.
      WorkingDirectory = "/persist/letta-household/.letta/lc-local-backend/memfs/agent-local-6e7b9ce6-880b-44ef-81cd-4a08c93fdf6d";
      Environment = "QMD_INDEX_ROOT=/persist/letta-household/.letta/lc-local-backend/memfs/agent-local-6e7b9ce6-880b-44ef-81cd-4a08c93fdf6d";
      ExecStart = "${payload}/refresh.sh";
      Nice = 10;
    };
  };

  systemd.timers.letta-history-index = {
    wantedBy = [ "timers.target" ];
    timerConfig = {
      OnBootSec = "5min";
      OnUnitActiveSec = "30min";
      Persistent = true;
    };
  };
}
