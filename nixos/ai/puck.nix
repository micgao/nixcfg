# Puck's tool sandbox — runs as `puck`, the host user from 2026-11-07.
#
# Design and the reasoning: docs/puck-container.md. Read that before changing
# this file; several choices here look arbitrary and are not.
#
# This is NOT where Puck runs. The host system unit (nixos/ai/letta.nix) is the
# only server; it owns /home/puck/.letta and pushes memory. This container is a
# shell with common tools and a read-only view of the state, entered with
# `puck-shell`. It deliberately has no letta binary and mounts the state
# read-only, because a sandbox that can become a second Puck is not a sandbox.
#
# Why podman rather than nspawn: hardware.nvidia-container-toolkit generates CDI
# specs, which only OCI runtimes read. nspawn would need /dev/nvidia* bind-mounted
# by hand. See "Why" in docs/puck-container.md.
{
  pkgs,
  config,
  lib,
  ...
}:
let
  # Slork: the other member of the household, on the Pi (see projects/slork.md).
  # Both values are stated once here because they appear in the wrapper below and
  # a typo in either produces "no agents found" rather than an error.
  slorkHost = "micgao@pi";
  slorkAgent = "agent-local-909e6e5d-bcf1-4d2e-ba83-b5ff5666f731";

  # Everything Puck reads or writes lives under his own home as of stage 2.
  # Changing this one value re-points every bind. It must change in the same
  # rebuild as the move: a container still bound to /home/micgao/.letta would
  # mount the frozen copy, start, look healthy, and write to a snapshot.
  puckHome = "/home/puck";

  # Bind only what the sandbox needs, with a mode per path. The mode matters:
  # a single `:rw` for everything is what let the sandbox write the live state.
  #
  # `.letta` is READ-ONLY on purpose. The host unit owns that directory; the
  # sandbox gets to look at the memory, not change it. Without this, removing the
  # server Cmd only removed the *documented* way to start a second Puck, not the
  # capability.
  #
  # NO SSH mounts (removed 2026-11-07). The previous list mounted the deploy key
  # and known_hosts "deliberately", on the theory that the container needed to
  # push. It does not: the host service pushes memory, and the mailbox crosses by
  # push from the host too. Mounting a private key into a sandbox that has no use
  # for it is how the POST-MOVE doc came to call a given permission a permission
  # failure — the key was reachable because it had been handed over.
  #
  # The mailbox is the clone, not Michael's Obsidian folder. Letters cross that
  # boundary by push, never by filesystem access. The clone stays writable: it is
  # a git checkout, and the sandbox is where reading letters happens.
  binds = [
    {
      path = "${puckHome}/.letta";
      mode = "ro";
    }
    {
      path = "${puckHome}/goodfellow-vault";
      mode = "rw";
    }
  ];

  volumeArgs = lib.concatMap (b: [
    "--volume"
    "${b.path}:${b.path}:${b.mode}"
  ]) binds;

  # The image is a TOOL SANDBOX, not a Puck. `letta-patched` is deliberately
  # absent (removed 2026-11-07): with the binary present and `.letta` mounted,
  # typing `letta` would start a second server against the same state — the exact
  # thing removing the Cmd was meant to prevent. A sandbox that cannot be trusted
  # to be one should not contain the thing it is meant to keep out.
  puckImage = pkgs.dockerTools.buildLayeredImage {
    name = "puck-tools";
    tag = "latest";
    contents = [
      pkgs.coreutils
      pkgs.bashInteractive
      pkgs.git
      pkgs.openssh
      pkgs.nodejs
      pkgs.ripgrep
      pkgs.curl
      pkgs.cacert
    ];
    config = {
      # NO server Cmd, deliberately (2026-11-07). This image used to start
      # `letta server --backend local` against the same /home/puck/.letta as the
      # host unit: two servers, one state, on one machine. That is not a sandbox,
      # it is a second Puck with a shadow identity — and on the first boot of
      # stage 2 it ran as uid 1001 in a namespace whose inside-root mapped to
      # host 1001, so it could read the memory but not write the home, and Bash
      # could not create its scratch directory. The host unit
      # (nixos/ai/letta.nix) is the only server. This image is a tool sandbox,
      # entered through `puck-shell` only.
      StopSignal = "SIGTERM";
      # Unused at runtime: `keep-id` below maps whoever invokes podman. Kept in
      # step with puck's uid so an image run without keep-id still lands on a
      # user that owns the bind-mounted files.
      User = "puck";
      Env = [
        "HOME=${puckHome}"
        "SSL_CERT_FILE=/etc/ssl/certs/ca-bundle.crt"
      ];
    };
  };

  # One container, defined once, used by the helpers below.
  runArgs = [
    "--name"
    "puck"
    "--replace"
    "--rm"
    # keep-id maps the invoking user to the same uid inside, so files written to
    # the bind mount stay owned by puck and the host-side server can still read
    # them. This is the property rootful podman would have lost.
    "--userns=keep-id"
  ]
  ++ volumeArgs
  ++ [
    # Host networking for now: the model APIs are reachable and no DNS/proxy
    # design is needed. Turn this off when Tailscale is wired in -- the
    # blast-radius benefit is not banked until it is. See "Open" in
    # docs/puck-container.md.
    "--network=host"
    # GPU via CDI, generated by hardware.nvidia-container-toolkit.
    "--device"
    "nvidia.com/gpu=all"
  ];
in
{
  # Rootless podman. The subuid/subgid range for puck is pinned in
  # nixos/system/users.nix, so it does not drift when /persist/userborn is
  # regenerated.
  virtualisation.podman = {
    enable = true;
    dockerCompat = false; # don't shadow a real docker binary if one is installed
  };

  # CDI specs, so `--device nvidia.com/gpu=all` resolves. Generates on boot and
  # on udev events; nothing to persist (the generator runs again each boot).
  hardware.nvidia-container-toolkit.enable = true;

  # A wrapper rather than a unit: the container is rootless and belongs to
  # puck's user session, so a system unit would run it as root and defeat the
  # point. Keeping the exact arguments in Nix means that if it breaks, the
  # command is in this file.
  #
  # `puck-container` is gone (2026-11-07): it launched the image detached with its
  # server Cmd, which was the second-Puck problem. An entry point whose only job
  # was to start a server that should not exist has no job left.
  #
  # The wrapper elevates itself. The old documented invocation was
  # `sudo -u puck -H puck-shell`, which failed in practice twice — once with a
  # chdir error, once with no runtime dir — because sudo gives a bare environment.
  # A documented command that does not work is worse than no wrapper, so the
  # elevation and the two environment variables live here instead of in
  # documentation someone has to remember.
  #
  # `$0` is NOT used for re-exec: under a symlinked or rewritten invocation it can
  # point somewhere unexpected and recurse. The store path is known at build time.
  environment.systemPackages = [
    # letta is exposed system-wide so `letta` resolves for puck and for the
    # service; it is deliberately NOT in the sandbox image.
    pkgs.letta-patched

    # Small CLI tools puck's own code shells out to. This list exists because of a
    # real failure (2026-11-10): the statusline ran `jq` to read a provider key, and
    # jq was installed ONLY in Michael's per-user profile. Every credit figure in the
    # statusline silently disappeared for days, because the call was wrapped in a
    # catch that swallowed "command not found" exactly like a network failure.
    #
    # The lesson is not "install jq" — it is that a tool puck reaches for must be on
    # a path puck is guaranteed to see, and `environment.systemPackages` is that path.
    # Anything a puck-side script exec's by bare name belongs here, not in a user
    # profile. Deliberately no nodejs or python: those are runtimes, and adding them
    # globally invites version drift against the ones the agents actually pin.
    pkgs.jq

    # bubblewrap: harmless to have, but it does NOT fix the "[sandbox] WARNING:
    # memory-subagent sandbox requested filesystem isolation" message, and was added
    # on 2026-11-10 under that mistaken belief. The real cause is upstream: letta-code
    # probes user namespaces by running
    #   bwrap --ro-bind / / --unshare-user /bin/true
    # and NixOS has no /bin/true, so a perfectly working probe reports "bwrap present
    # but user namespaces are unavailable". The same probe with a real path exits 0,
    # verified 2026-11-10. Dreams therefore run unfenced regardless of this.
    # Kept anyway: bwrap is a useful tool to have on a host like this, and removing
    # it would mean another rebuild to re-add later. The fix belongs upstream
    # (resolve `true` from PATH); see operations/engine-history.md.
    pkgs.bubblewrap

    # `letta` as Slork, on the Pi, from Michael's terminal. Same reasoning as
    # puck-letta: the correct invocation is four things long and unmemorable, so it
    # lives in Nix rather than in documentation someone has to remember.
    #
    # Two differences from puck-letta, both forced by the machine boundary:
    #   - It uses `sudo -u slork` ON THE PI, not here — slork does not exist on this
    #     host, and the agent's home is /var/lib/slork there.
    #   - HOME must be set explicitly. `sudo -u` gives a bare environment, and the
    #     local backend reads .letta/ relative to HOME; without it the CLI looks in
    #     /root and reports no agents at all.
    #
    # Deliberately NOT the resident listener: slork-listener.service is a long-lived
    # session that owns the cron scheduler lease. This is a throwaway session for
    # talking to him now. Starting both would be two Slorks on one store.
    #
    # `-t -t` forces a TTY even when this is run through a pipe, because the CLI is
    # an interactive TUI and refuses to start without one.
    #
    # The cd matters more than it looks. Without it sudo gives the CALLER's cwd, the
    # CLI walks up from there looking for a project, finds /home/micgao, and dies
    # with "EACCES mkdir /home/micgao/.letta" before the agent ever runs. `env -C`
    # is not used because sudo-rs refuses it, the same way it refused `sudo -D` in
    # puck-shell; `cd` inside a `sh -c` is the portable form.
    #
    # Arguments are forwarded through `sh -c '...' _ "$@"`, so flags like -p reach
    # letta rather than being eaten by sh.
    (pkgs.writeShellScriptBin "slork-letta" ''
      set -euo pipefail
      if [ "$(id -un)" != puck ]; then
        cd / 2>/dev/null || true
        exec sudo -u puck -H -- "$0" "$@"
      fi
      # The remote command is ONE quoted string. Splitting it across words makes
      # ssh treat `sudo` as a second destination rather than the command to run,
      # which is how the first version failed with EACCES on /var/lib/slork — the
      # CLI ran as micgao, not as slork, and could not create its own config dir.
      exec ${pkgs.openssh}/bin/ssh -t -t ${slorkHost} \
        "sudo -u slork sh -c 'cd /var/lib/slork/workspace && HOME=/var/lib/slork PATH=/usr/local/bin:/usr/bin:/bin exec /opt/nodejs/bin/letta --backend local --agent ${slorkAgent} \"\$@\"' _ $(printf '%q ' "$@")"
    '')

    (pkgs.writeShellScriptBin "puck-shell" ''
      set -euo pipefail
      self=${placeholder "out"}/bin/puck-shell

      # Guard against re-elevating, by NAME not by number. A uid cannot be read
      # from config.users.users.puck.uid (NixOS leaves it null and allocates it at
      # build time) and ids.uids.puck does not exist, so comparing "$(id -u)" to a
      # computed number produced `-ne ""` — which is always true, and would have
      # re-elevated forever. `id -un` needs no config and cannot be empty.
      #
      # This also cannot be an exported variable: sudo strips the environment, so
      # a PUCK_INNER marker never survives the hop and the elevated copy tries
      # again — as puck, who is not in wheel, giving "I'm afraid I can't do that".
      if [ "$(id -un)" != puck ]; then
        # sudo inherits the CALLER's cwd. A caller in /home/micgao (mode 0700)
        # makes the re-exec die with "cannot chdir" before any logic runs, and
        # `cd /home/puck` cannot run here because this branch IS the caller.
        # So cd to a directory everyone can traverse and let sudo inherit it.
        # `sudo -D` is not an option: sudo-rs 0.2.15 refuses it with a command.
        # The `|| true` is not defensive noise. This `cd` is a builtin that takes
        # its path from the CALLER's cwd, and sudo-rs is permitted to be strict
        # about what it executes in a directory it does not know: called from
        # somewhere it disallows, this line can fail before the exec below is
        # reached, and `set -e` would turn that into a bare exit. Failing here is
        # survivable; the next line replaces this shell as puck either way.
        cd / 2>/dev/null || true
        exec sudo -u puck -H -- "$self" "$@"
      fi
      cd /home/puck

      # Rootless podman needs a runtime dir owned by the calling user, and sudo -u
      # does not create one.
      export XDG_RUNTIME_DIR="''${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
      export DBUS_SESSION_BUS_ADDRESS="''${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}"

      image=${puckImage}
      exec ${pkgs.podman}/bin/podman run -it \
        ${
          lib.escapeShellArgs (
            runArgs
            ++ [
              "--entrypoint"
              "${pkgs.bashInteractive}/bin/bash"
            ]
          )
        } \
        "''${1:-docker-archive:$image}"
    '')
    # `letta` as puck, with puck's runtime dir. Michael's own documented command was
    #   sudo -u puck -H env -C /home/puck XDG_RUNTIME_DIR=/run/user/$(id -u puck) letta
    # which is correct and unmemorable. Same contract as puck-shell — a command that
    # has to be reconstructed from memory is a command that gets run wrong — but a
    # different job: puck-shell enters the sandbox image, this one talks to the
    # local agent runtime that puck side already serves.
    #
    # The lesson from puck-shell applies line for line: re-elevate by NAME (uid is
    # allocated at build time and cannot be compared), never by an exported marker
    # (sudo strips the environment), never via "$0" (a rewritten invocation can
    # recurse), and `cd /` before the hop so a caller sitting in a 0700 home does
    # not die on chdir before any logic runs.
    (pkgs.writeShellScriptBin "puck-letta" ''
      set -euo pipefail
      self=${placeholder "out"}/bin/puck-letta

      if [ "$(id -un)" != puck ]; then
        cd / 2>/dev/null || true
        exec sudo -u puck -H -- "$self" "$@"
      fi
      cd /home/puck

      # sudo -u creates no runtime dir, and the CLI's local backend needs one.
      export XDG_RUNTIME_DIR="''${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
      export DBUS_SESSION_BUS_ADDRESS="''${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}"

      # Bare invocation lands in the *last session* for this cwd, and that record
      # is written by every client session that exits here — wake events included.
      # So an overnight heartbeat owns the front door and Michael drops into a
      # random wake conversation. With no arguments, pin the target instead:
      # the agent's default conversation (stable; --conv default needs --agent),
      # with the agent id read live from the settings file so this survives an
      # agent recreation. Explicit arguments still pass through untouched.
      if [ "$#" -eq 0 ]; then
        agent=${pkgs.jq}/bin/jq -r '.sessionsByServer // {} | to_entries[0].value.agentId // empty' "$HOME/.letta/projects/home_puck/settings.local.json" 2>/dev/null || true
        if [ -n "$agent" ]; then
          exec ${pkgs.letta-patched}/bin/letta --conversation default --agent "$agent"
        fi
      fi
      exec ${pkgs.letta-patched}/bin/letta "$@"
    '')
  ];
}
