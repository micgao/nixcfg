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
        isNormalUser = true;
        group = "puck";
        home = "/home/puck";
        createHome = true;
        # Write access to the mailbox bare repo at /srv/goodfellow (micgao:users,
        # mode 2775), so a letter I commit in my clone can be pushed to it. Set
        # 2026-11-07 after the first push failed with "unable to create temporary
        # object directory". Read without this, not write — the group is the
        # grant, nothing more.
        extraGroups = [ "users" ];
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
      micgao = {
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
        ];
        packages = with pkgs; [
          inputs.wezterm.packages.${system}.default
          inputs.ghostty.packages.${system}.default
          inputs.fsel.packages.${system}.default
          inputs.llm-agents.packages.${system}.pi
          inputs.claude-desktop.packages.${system}.claude-desktop
          inputs.llm-agents.packages.${system}.fx
          inputs.llm-agents.packages.${system}.amp
          inputs.llm-agents.packages.${system}.nono
          inputs.llm-agents.packages.${system}.grok-bot
          inputs.llm-agents.packages.${system}.grok
          inputs.llm-agents.packages.${system}.chatgpt
          inputs.llm-agents.packages.${system}.codex
          inputs.llm-agents.packages.${system}.cursor-agent
          inputs.llm-agents.packages.${system}.qmd
          inputs.llm-agents.packages.${system}.opencode2
          inputs.llm-agents.packages.${system}.opencode2-desktop
          inputs.llm-agents.packages.${system}.herdr
          inputs.llm-agents.packages.${system}.herdr-app
          inputs.llm-agents.packages.${system}.herdr-core
          t3code
          dsh
          letta-patched
          unsloth-nix
          magpie
          claude-code
          signal-desktop
          signal-cli
          telegram-desktop
          passt
          inori
          rmpc
          kitty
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
    # Declared explicitly because puck's `group = "puck"` names it; NixOS does
    # not infer groups from a user's primary group name.
    groups.puck = { };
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
