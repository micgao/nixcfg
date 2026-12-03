# Manual QMD history refresh — no timer, no service.
#
# History: this module was `letta-history-index.timer` (systemd, every 30 min),
# which the 2026-12-02 GPU wedge investigation convicted as the likely crash
# trigger (all four wedges landed within minutes of a run; qmd ships
# ggml-Vulkan). Michael commented the import out and chose manual runs.
# The payload (refresh.sh + exporter + sources) still lives in ./payload and
# is realized into the store here; the bin below is the only entry point.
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
  # re-embeds them with qmd. Run `qmd-history-refresh` when you want the
  # `history` collection current; without a run it silently freezes at the
  # days it last saw.
  payload = pkgs.runCommand "letta-history-search" { } ''
    mkdir -p $out
    cp ${./payload/letta-history-export.py} $out/letta-history-export.py
    cp ${./payload/history-sources.json} $out/history-sources.json
    install -m 755 ${./payload/refresh.sh} $out/refresh.sh
  '';

  # `letta` is resolved at run time from the user profile rather than pinned
  # here: letta-code is installed by a separate override and its store path
  # changes on every version bump, which would otherwise pin this bin to an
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

  qmd-history-refresh = pkgs.writeShellScriptBin "qmd-history-refresh" ''
    # Runs as the invoking user; the payload script cds to the seat-local qmd
    # index root itself (QMD_INDEX_ROOT) and asserts the Index: line, so a
    # wrong-store refresh fails loudly. python3 falls back to `nix shell`
    # inside the script; qmd comes from the micgao profile or nixpkgs.
    exec ${payload}/refresh.sh "$@"
  '';
in
{
  environment.systemPackages = [
    inputs.llm-agents.packages.${system}.qmd
    letta
    qmd-history-refresh
  ];
}
