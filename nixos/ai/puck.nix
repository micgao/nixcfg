# DRAFT — proposed replacement for puck.nix. Not imported. See SIMPLIFY-NOTES.md.
#
# Puck's tool sandbox and the three entry-point wrappers. Puck himself runs in
# nixos/ai/letta.nix; this file only provides ways in. Reasoning:
# docs/puck-container.md and SIMPLIFY-NOTES.md.
#
# No podman, no image, no CDI: the sandbox is a bubblewrap namespace over the
# host's own store. Same uid inside as outside (what --userns=keep-id gave), the
# same two binds, nothing else of /home visible.
{
  config,
  inputs,
  pkgs,
  lib,
  ...
}:
let
  # Slork, on the Pi. A typo in either gives "no agents found", not an error.
  slorkHost = "micgao@pi";
  slorkAgent = "agent-local-909e6e5d-bcf1-4d2e-ba83-b5ff5666f731";

  puckHome = config.users.users.puck.home;

  # Tools visible inside puck-shell, and nothing else on PATH.
  sandboxTools = pkgs.buildEnv {
    name = "puck-shell-tools";
    paths = with pkgs; [
      coreutils
      bashInteractive
      git
      openssh
      nodejs
      ripgrep
      curl
      cacert
    ];
  };

  # Every wrapper re-execs itself as puck. Why each line is shaped this way
  # (guard by name, store path not $0, cd / before sudo) is in
  # SIMPLIFY-NOTES.md and the git history of puck.nix; it is written once here.
  asPuck =
    name: body:
    pkgs.writeShellScriptBin name ''
      set -euo pipefail
      if [ "$(id -un)" != puck ]; then
        cd / 2>/dev/null || true
        exec sudo -u puck -H -- ${placeholder "out"}/bin/${name} "$@"
      fi
      cd ${puckHome}
      export XDG_RUNTIME_DIR="''${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
      export DBUS_SESSION_BUS_ADDRESS="''${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}"
      ${body}
    '';
in
{
  environment.systemPackages = [
    # On the system path so `letta` resolves for puck and the services. Absent
    # from the sandbox on purpose: no second server against the same state.
    pkgs.letta-patched

    # Tools puck's own scripts exec by bare name must be here, not in a user
    # profile (the 2026-11-10 jq/statusline failure).
    pkgs.jq

    # Present for general use; does NOT fix letta's /bin/true sandbox probe
    # (docs/features.md#letta). Now also the puck-shell runtime.
    pkgs.bubblewrap

    # A shell with tools, ~/.letta read-only, the mailbox clone read-write, and
    # the rest of /home (including ~/.config/letta-app-server/token and ~/.ssh)
    # absent. Host network, as before; see "Open" in docs/puck-container.md.
    # /etc's resolv.conf, passwd and group are symlinks into /run and /persist
    # on this host, so those three targets are bound individually.
    (asPuck "puck-shell" ''
      exec ${lib.getExe pkgs.bubblewrap} \
        --unshare-all --share-net --die-with-parent \
        --ro-bind /nix/store /nix/store \
        --ro-bind /etc /etc \
        --dev /dev --proc /proc --tmpfs /tmp --tmpfs /run \
        --ro-bind /run/systemd/resolve /run/systemd/resolve \
        --ro-bind /persist/userborn/passwd /persist/userborn/passwd \
        --ro-bind /persist/userborn/group /persist/userborn/group \
        --tmpfs /home --dir ${puckHome} \
        --ro-bind ${puckHome}/.letta ${puckHome}/.letta \
        --bind ${puckHome}/goodfellow-vault ${puckHome}/goodfellow-vault \
        --chdir ${puckHome} \
        --clearenv \
        --setenv HOME ${puckHome} \
        --setenv USER puck \
        --setenv TERM "''${TERM:-xterm-256color}" \
        --setenv PATH ${sandboxTools}/bin \
        --setenv SSL_CERT_FILE ${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt \
        -- ${pkgs.bashInteractive}/bin/bash "$@"
    '')

    # `letta` as puck, with a runtime dir: the CLI's local backend needs one.
    (asPuck "puck-letta" ''
      exec ${lib.getExe pkgs.letta-patched} "$@"
    '')

    # porch-chat as puck: it reads puck's own ~/.config/puck-chat/env and
    # token, so nothing of the App Server is shared with the caller's uid.
    (asPuck "porch-chat" ''
      exec ${lib.getExe inputs.porch.packages.${pkgs.stdenv.hostPlatform.system}.porch-chat} "$@"
    '')

    # `letta` as Slork on the Pi, a throwaway session (NOT the resident
    # slork-listener). Runs as puck here so it uses puck's SSH identity.
    # The remote command must stay ONE quoted string, or ssh reads `sudo` as a
    # destination; `-t -t` because the CLI is a TUI; the `cd` because otherwise
    # the CLI walks up from the caller's cwd and dies on EACCES.
    (asPuck "slork-letta" ''
      exec ${pkgs.openssh}/bin/ssh -t -t ${slorkHost} \
        "sudo -u slork sh -c 'cd /var/lib/slork/workspace && HOME=/var/lib/slork PATH=/usr/local/bin:/usr/bin:/bin exec /opt/nodejs/bin/letta --backend local --agent ${slorkAgent} \"\$@\"' _ $(printf '%q ' "$@")"
    '')
  ];
}
