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
      puck = {
        uid = 1001;
        isNormalUser = true;
        group = "users";
        home = "/var/empty";
        shell = pkgs.bashInteractive;
      };
      nova = {
        uid = 1002;
        isNormalUser = true;
        group = "users";
        home = "/var/empty";
        extraGroups = [
          "goodfellow"
        ];
        shell = pkgs.bashInteractive;
      };
      slork = {
        uid = 1003;
        isNormalUser = true;
        group = "users";
        home = "/var/empty";
        extraGroups = [
          "goodfellow"
        ];
        shell = pkgs.bashInteractive;
      };
      skye = {
        uid = 1004;
        isNormalUser = true;
        group = "users";
        home = "/var/empty";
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
          "dialout"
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
          inputs.llm-agents.packages.${system}.claude-code
          inputs.llm-agents.packages.${system}.pi
          inputs.llm-agents.packages.${system}.aven
          inputs.llm-agents.packages.${system}.antigravity-hub
          inputs.llm-agents.packages.${system}.antigravity-cli
          inputs.llm-agents.packages.${system}.nono
          inputs.llm-agents.packages.${system}.chatgpt
          inputs.llm-agents.packages.${system}.codex
          inputs.llm-agents.packages.${system}.opencode2
          inputs.llm-agents.packages.${system}.herdr-app
          inputs.llm-agents.packages.${system}.herdr-core
          inputs.llm-agents.packages.${system}.omp
          inputs.llm-agents.packages.${system}.dsh
          inputs.llm-agents.packages.${system}.xibe
          inputs.llm-agents.packages.${system}.pi-bolt
          inputs.llm-agents.packages.${system}.magpie
          antigravity-acp
          letta-patched
          letta-acp
          pi-roam
          nodecode
          freehand
          unsloth-nix
          reaper-wayland
          yabridge
          yabridgectl
          languid
          pi-roam
          yazi
          telegram-desktop
          arduino-ide
          spotify
          wl-clipboard-rs
          passt
          rmpc
          nh
          kitty
          ghostty
          zed-editor
          copilot-language-server
          marksman
          markdown-oxide
          nixd
	  nil
          discord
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
