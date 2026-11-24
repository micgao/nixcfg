{
  inputs,
  config,
  pkgs,
  ...
}:
let
  system = pkgs.stdenv.hostPlatform.system;
in
{
  users = {
    mutableUsers = false;
    users = {
      root = {
        hashedPasswordFile = config.sops.secrets."passwords/root".path;
      };
      # Puck's own account, from stage 2 (2026-11-07): the agent runs as `puck`
      # rather than as micgao, so its memory is owned by a principal that is not
      # the agent's own identity and file permissions do the work that rules could
      # only ask for.
      #
      # isNormalUser rather than isSystemUser, checked in users-groups.nix:
      # isSystemUser only picks a sub-1000 uid range and creates nothing, so
      # /home/puck would not exist. isNormalUser is mkDefault-true for createHome,
      # home and group, so the group can be overridden to a dedicated one while
      # keeping home creation. No password: nothing logs in as puck; it exists to
      # own files and run the server.
      puck = {
        uid = 1001; # pinned: initrd ownership and runtime paths use the number
        isNormalUser = true;
        # PRIMARY group is `users`, not a private per-user group (changed
        # 2026-11-10). This is the whole fix for a class of permission failures in
        # /srv/goodfellow/repos: the group a new file inherits is the creator's
        # PRIMARY group, so with a private primary pod every file puck wrote was
        # group-`puck` and nobody else could touch it — 644 puck:puck, while the
        # directory above was correctly micgao:users 2775 and looked fine.
        # Supplementary membership does not help here: it grants access to files
        # others made group-`users`, and does nothing for files puck creates.
        #
        # Puck is a shared worker in a house several Unix users write to, not a
        # private account, so `users` is the honest primary. The cost is that
        # puck's own files are now group-writable by everyone in `users` — accepted
        # deliberately, because nothing puck writes is secret from the household.
        group = "users";
        home = "/home/puck";
        createHome = true;
        extraGroups = [
          "users"
          "goodfellow"
        ];
        shell = pkgs.bashInteractive;
        # Pinned for the same reason as micgao's: rootless podman maps puck into
        # this range, and a shifted range would orphan container storage.
        subUidRanges = [
          {
            startUid = 200000;
            count = 65536;
          }
        ];
        subGidRanges = [
          {
            startGid = 200000;
            count = 65536;
          }
        ];
      };
      # Muse's landing account (2026-11-09). A remote agent dialling in over Tailscale
      # SSH to talk to Puck, and nothing else.
      #
      # NOT micgao. The reason the container exists applies here exactly: an upstream
      # service should reach what it needs and no more. Logging in as micgao would hand
      # a cloud VM this desktop's account — the Claude/Codex credentials, the vault, the
      # sudo in wheel — which is the boundary undone to save one user.
      #
      # isSystemUser, not isNormalUser: no password, nothing to log in as locally.
      # getHome creates an empty directory. The shell is bash because Tailscale SSH
      # needs something to exec; what Muse may *do* is decided by the ACL rule on
      # Michael's side (tag:muse -> ssh:muse@xddd) and by what is on PATH here.
      muse = {
        isSystemUser = true;
        group = "muse";
        home = "/home/muse";
        createHome = true;
        shell = pkgs.bashInteractive;
        # `hc` is per-user here (it lives in micgao's profile), so Muse needs her own
        # copy rather than a system-wide one — the same reasoning that kept
        # letta-patched out of the sandbox image. What she can reach is then exactly
        # what is in this list.
        packages = [ inputs.llm-agents.packages.${system}.herdr-core ];
        # Write access to the shared directory at /srv/goodfellow so she and Puck can
        # exchange files. Same grant Puck has, for the same reason and no more.
        # Verified 2026-11-09 that /srv contains no OTHER group-writable path, so
        # joining `users` buys the mailbox and nothing else.
        extraGroups = [ "users" ];
      };
      micgao = {
        uid = 1000; # pinned for the same reason as puck's
        isNormalUser = true;
        hashedPasswordFile = config.sops.secrets."passwords/micgao".path;
        shell = pkgs.zsh;
        # Pinned rather than left to autoSubUidGidRange, which allocates a free
        # range at generation time. Rootless podman maps micgao into this range,
        # so files it writes (under ~/.local/share/containers) carry subuid
        # ownership; a regenerated range that happened to shift would orphan
        # them. The value matches what autoallocation already produced.
        subUidRanges = [
          {
            startUid = 100000;
            count = 65536;
          }
        ];
        subGidRanges = [
          {
            startGid = 100000;
            count = 65536;
          }
        ];
        extraGroups = [
          "wheel"
          "video"
          "audio"
          "i2c"
          "rtkit"
          "input"
          "kvm"
          "goodfellow"
        ];
        packages = with pkgs; [
          inputs.wezterm.packages.${system}.default
          inputs.fsel.packages.${system}.default
          inputs.llm-agents.packages.${system}.pi
          inputs.claude-desktop.packages.${system}.claude-desktop
          inputs.llm-agents.packages.${system}.fx
          inputs.llm-agents.packages.${system}.aven
          inputs.llm-agents.packages.${system}.antigravity-hub
          inputs.llm-agents.packages.${system}.antigravity-cli
          inputs.llm-agents.packages.${system}.nono
          inputs.llm-agents.packages.${system}.grok-bot
          inputs.llm-agents.packages.${system}.grok
          inputs.llm-agents.packages.${system}.chatgpt
          inputs.llm-agents.packages.${system}.codex
          inputs.llm-agents.packages.${system}.qmd
          inputs.llm-agents.packages.${system}.opencode2
          inputs.llm-agents.packages.${system}.herdr-app
          inputs.llm-agents.packages.${system}.herdr-core
          t3code
          dsh
          letta-patched
          unsloth-nix
          magpie
          reaper-wayland
          claude-code
          signal-cli
          telegram-desktop
          spotify
          wl-clipboard-rs
          wl-clip-persist
          passt
          inori
          rmpc
          kitty
          ghostty
          zed-editor
          discord
          protonplus
          gitui
          wiremix
          obsidian
          feather
          rose-pine-hyprcursor
          mangohud
          keepassxc
          ripgrep
          fzf
          fd
          jq
          bottom
          procs
          ov
        ];
      };
    };
    # Write access to /srv/goodfellow (goodfellow.nix). The gid is pinned because
    # the initrd sets ownership by number (storage/ephemeral-root.nix).
    groups.goodfellow.gid = 2000;
    # Not puck's primary group, but the Group= of its services.
    groups.puck = { };
    groups.muse = { };
  };

  services = {
    userborn = {
      enable = true;
      static = false;
      importLegacyState = false;
      passwordFilesLocation = "/persist/userborn";
    };
  };
}
