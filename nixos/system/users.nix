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
      # Nova's own account. Nova was Michael's previous Muse, resident on
      # muse-1 (both retired). Like puck's, the account exists to be a
      # principal: the files she wrote in the shared trees
      # (/srv/goodfellow/link, group `users`; the repos, group `goodfellow`)
      # are owned by someone who is actually her. No password: nothing logs
      # in as nova.
      nova = {
        uid = 1002; # next in line after micgao (1000) and puck (1001)
        isNormalUser = true;
        # Primary group `users`, for the same reason as puck's: files she
        # creates inherit the group of the tree they land in, not a private
        # group nobody else can write to.
        group = "users";
        # On the persistent subvolume directly, like puck's home: /home is
        # ephemeral here, and an account whose home evaporates at reboot is
        # a riddle, not a residence.
        home = "/persist/nova";
        extraGroups = [
          "goodfellow"
        ];
        shell = pkgs.bashInteractive;
      };
      # Slork's own account. She is a household resident agent and lives on
      # the Pi. Like puck's and nova's, the account exists to be a principal:
      # files she writes in /srv/goodfellow (repos, group `goodfellow`; the
      # shared trees, group `users`) are owned by someone who is actually
      # her. No password: nothing logs in as slork yet; her door (Tailscale
      # SSH from the Pi) needs a tailnet ACL grant, which is Michael's hand,
      # and gets declared when given.
      slork = {
        uid = 1003; # next in line after micgao (1000), puck (1001), nova (1002)
        isNormalUser = true;
        # Primary group `users`, for the same reason as puck's and nova's:
        # files she creates inherit the group of the tree they land in, not
        # a private group nobody else can write to.
        group = "users";
        # On the persistent subvolume directly, like puck's and nova's homes:
        # /home is ephemeral here, and an account whose home evaporates at
        # reboot is a riddle, not a residence.
        home = "/persist/slork";
        extraGroups = [
          "goodfellow"
        ];
        shell = pkgs.bashInteractive;
      };
      micgao = {
        uid = 1000;
        isNormalUser = true;
        hashedPasswordFile = config.sops.secrets."passwords/micgao".path;
        shell = pkgs.zsh;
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
          inputs.llm-agents.packages.${system}.orca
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
