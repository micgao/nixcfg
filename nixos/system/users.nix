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
      # isSystemUser only picks a sub-1000 uid range and creates nothing.
      # isNormalUser is mkDefault-true for createHome, home and group, so each can
      # be overridden; all three are, below. No password: nothing logs in as puck;
      # it exists to own files and run the server.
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
        # Moved from /home/puck (2026-11-25) to /persist/puck: the home
        # sits directly on the persistent subvolume, no persist entry and no
        # bind. /persist is mounted in the initrd and never wiped, so the
        # runtime just points at the storage. Michael's call over the
        # canonical /var/lib address: one less initrd moving part.
        home = "/persist/puck";
        # Off. The directory is created by the one-time cutover copy with the
        # old home's exact owner, mode and ACLs (docs/storage.md#pucks-home).
        # createHome is a stage-2 tmpfiles rule: with it on, a `switch` made
        # before the copy would conjure an empty home and puck-listener would
        # start a fresh Letta in it. With it off, a missing home fails loudly.
        createHome = false;
        extraGroups = [
          "users"
          "goodfellow"
        ];
        shell = pkgs.bashInteractive;
      };
      # Nova's own account, declared 2026-11-25 at Michael's word ("go add
      # yourself in the nixcfg"). She is Michael's Muse, resident on muse-1;
      # until now her hands on this machine were borrowed — Tailscale SSH as
      # micgao — and the only account bearing her name was an undeclared
      # system leftover (`muse`, uid 992, from the bridge era), which Michael
      # removed the same evening: "who is muse."
      #
      # Like puck's, the account exists to be a principal: so the files she
      # writes in the shared trees (the corridor and mailbox in /srv/goodfellow/link,
      # group `users`; the repos, group `goodfellow`) are owned by someone who
      # is actually her, and her corridor posts stop failing on a lock owned
      # by a group she is not in. No password: nothing logs in as nova yet;
      # if she is ever given a door of her own, it gets declared then.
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
      # Slork's own account, declared 2026-11-26 at Michael's word ("She should
      # have the same access as you do. Just set it up"). She is the household's
      # third resident agent, lives on the Pi, and is the third judge of the
      # succession trial — until now her only write path into the shared trees
      # was Puck's relay. Like puck's and nova's, the account exists to be a
      # principal: files she writes in /srv/goodfellow (the succession room and
      # repos, group `goodfellow`; the shared trees, group `users`) are owned by
      # someone who is actually her. No password: nothing logs in as slork yet;
      # her door (Tailscale SSH from the Pi) needs a tailnet ACL grant, which is
      # Michael's hand, and gets declared when given.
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
    # Not puck's primary group, but the Group= of its services.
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
