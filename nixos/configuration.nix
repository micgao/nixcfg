{
  inputs,
  config,
  lib,
  pkgs,
  ...
}:

let
  system = pkgs.stdenv.hostPlatform.system;
in

{
  imports = [
    ./hardware-configuration.nix
    ./disko-config.nix
    ./disko-ephemeral.nix
    ./ephemeral-root.nix
    ./secrets.nix
    ./cachix.nix
    ./nix.nix
    ./nvidia.nix
    ./gaming.nix
    ./audirvana.nix
    ./ollama.nix
    ./mpd.nix
    ./upmpdcli.nix
    ./polkitagent.nix
    ./hermes-agent.nix
    ./letta.nix
    ./zram.nix
    ./backup.nix
    inputs.disko.nixosModules.disko
    inputs.sops-nix.nixosModules.sops
    inputs.nix-index-database.nixosModules.default
    inputs.hyprland.nixosModules.default
    inputs.helium.nixosModules.default
  ];
  boot = {
    kernelPackages = pkgs.linuxPackages_latest;
    loader = {
      systemd-boot = {
        enable = true;
        consoleMode = "auto";
        configurationLimit = 5;
      };
      efi.canTouchEfiVariables = true;
    };
    initrd = {
      kernelModules = [
        "nvidia"
        "nvidia_modeset"
        "nvidia_uvm"
        "nvidia_drm"
      ];
    };
  };

  console = {
    colors = [
      "0F1014"
      "f58ee0"
      "8eb5f5"
      "9898a6"
      "c58fff"
      "fdfdfe"
      "ffbb88"
      "868690"
      "131317"
      "f58ee0"
      "8eb5f5"
      "9898a6"
      "c58fff"
      "fdfdfe"
      "ffbb88"
      "868690"
    ];
  };

  nixpkgs = {
    config = {
      allowUnfree = true;
      cudaSupport = true;
    };
    overlays = [
      inputs.self.overlays.default
    ];
  };

  networking = {
    hostName = "XDDD";
    dhcpcd.enable = false;
    wireless.iwd = {
      enable = true;
      settings = {
        General = {
          EnableNetworkConfiguration = true;
          AddressRandomization = "once";
        };
      };
    };
    extraHosts = ''
      # 0.0.0.0 dota2.com
      # 0.0.0.0 www.dota2.com
      # :: dota2.com
    '';
  };

  time.timeZone = "America/Toronto";

  i18n.defaultLocale = "en_CA.UTF-8";

  users = {
    mutableUsers = false;
    users = {
      root = {
        hashedPasswordFile = config.sops.secrets."passwords/root".path;
      };
      micgao = {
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
        ];
        packages = with pkgs; [
          inputs.wezterm.packages.${system}.default
          inputs.ghostty.packages.${system}.default
          inputs.fsel.packages.${system}.default
          inputs.pi.packages.${system}.pi
          inputs.claude-desktop.packages.${system}.claude-desktop
          inputs.llm-agents.packages.${system}.dsh
          inputs.llm-agents.packages.${system}.fx
          inputs.llm-agents.packages.${system}.t3code
          inputs.llm-agents.packages.${system}.t3code-desktop
          inputs.llm-agents.packages.${system}.grok-bot
          inputs.llm-agents.packages.${system}.grok
          inputs.llm-agents.packages.${system}.chatgpt
          inputs.llm-agents.packages.${system}.codex
          inputs.llm-agents.packages.${system}.cursor-agent
          inputs.llm-agents.packages.${system}.qmd
          letta-code
          unsloth-nix
          magpie
          claude-code
          signal-desktop
          signal-cli
          telegram-desktop
          passt
          inori
          rmpc
          herdr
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
  };

  hardware = {
    i2c.enable = true;
    graphics = {
      enable = true;
      enable32Bit = true;
    };
    enableRedistributableFirmware = true;
  };

  networking.firewall.trustedInterfaces = [ "tailscale0" ];

  services = {
    tailscale = {
      enable = true;
      openFirewall = true;
      extraSetFlags = [ "--ssh" ];
      disableUpstreamLogging = true;
    };
    resolved.enable = true;
    xserver = {
      videoDrivers = [ "nvidia" ];
      xkb = {
        model = "pc105";
        layout = "us,ca";
      };
    };
    userborn = {
      enable = true;
      static = false;
      importLegacyState = false;
      passwordFilesLocation = "/persist/userborn";
    };
    greetd = {
      enable = true;
      settings = {
        default_session = {
          user = "greeter";
          command = "${lib.getExe pkgs.tuigreet}";
        };
      };
      useTextGreeter = true;
    };
    oo7.enable = true;
    dunst = {
      enable = true;
      enableWayland = true;
    };
    pipewire = {
      enable = true;
      audio.enable = true;
      alsa.enable = true;
      alsa.support32Bit = true;
      pulse.enable = true;
      jack.enable = true;
      wireplumber.enable = true;
      socketActivation = true;
      extraConfig = {
        pipewire = {
          "50-hq-audio" = {
            "context.properties" = {
              "cpu.zero.denormals" = true;
              "default.clock.rate" = 48000;
              "default.clock.allowed-rates" = [
                44100
                48000
                88200
                96000
                176400
                192000
                352800
                384000
                705600
                768000
              ];
              "default.clock.quantum" = 1024;
              "default.clock.min-quantum" = 512;
              "default.clock.max-quantum" = 8192;
              "settings.check-quantum" = true;
              "settings.check-rate" = true;
            };
          };
        };
      };
    };
    udisks2 = {
      enable = true;
      mountOnMedia = true;
    };
    fstrim.enable = true;
    dbus = {
      enable = true;
      implementation = "broker";
    };
    tuned = {
      enable = true;
      ppdSupport = true;
      settings = {
        daemon = true;
        dynamic_tuning = true;
        reapply_sysctl = true;
        update_interval = 60;
        sleep_interval = 10;
      };
      recommend = {
        latency-performance = { };
      };
      ppdSettings = {
        main = {
          default = "performance";
        };
        profiles = {
          power-saver = "powersave";
          balanced = "balanced";
          performance = "latency-performance";
        };
      };
    };
    scx-loader = {
      enable = true;
      config = {
        default_mode = "Auto";
      };
    };
  };

  programs = {
    nano.enable = false;
    nh.enable = true;
    zsh.enable = true;
    nushell.enable = true;
    ssh.startAgent = true;
    zoxide.enable = true;
    vivid.enable = true;
    bat.enable = true;
    direnv = {
      enable = true;
      nix-direnv.enable = true;
    };
    foot.enable = true;
    obs-studio.enable = true;
    nix-index-database = {
      enable = true;
      comma.enable = true;
    };
    helium = {
      enable = true;
      flags = [
        "--ozone-platform-hint=auto"
        "--enable-features=WaylandLinuxDrmSyncobj"
      ];
    };
    firefox = {
      enable = true;
      package = inputs.firefox-nightly.packages.${system}.firefox-nightly-bin;
    };
    neovim = {
      enable = true;
      package = inputs.neovim.packages.${system}.default;
      defaultEditor = true;
      viAlias = true;
    };
    hyprland = {
      enable = true;
      package = inputs.hyprland.packages.${system}.hyprland;
      portalPackage = inputs.hyprland.packages.${system}.xdg-desktop-portal-hyprland;
    };
    yazi = {
      enable = true;
      package = inputs.yazi.packages.${system}.default;
    };
    dconf.enable = true;
    virt-manager.enable = true;
  };

  virtualisation = {
    libvirtd = {
      enable = true;
      onBoot = "ignore";
      qemu = {
        package = pkgs.qemu_kvm;
        runAsRoot = false;
        swtpm.enable = true;
      };
    };
  };

  security = {
    pam.services = {
      greetd.oo7.enable = true;
      login.oo7.enable = true;
    };
    sudo.enable = false;
    sudo-rs = {
      enable = true;
      wheelNeedsPassword = true;
    };
    rtkit.enable = true;
    polkit.enable = true;
    run0 = {
      enable = true;
      wheelNeedsPassword = true;
    };
  };

  environment = {
    sessionVariables = {
      XDG_CACHE_HOME = "$HOME/.cache";
      XDG_CONFIG_HOME = "$HOME/.config";
      XDG_DATA_HOME = "$HOME/.local/share";
      XDG_STATE_HOME = "$HOME/.local/state";
    };
    shells = with pkgs; [
      zsh
      nushell
    ];
    systemPackages = with pkgs; [
      git
    ];
  };

  xdg = {
    icons.enable = true;
    portal = {
      enable = true;
      xdgOpenUsePortal = true;
      extraPortals = with pkgs; [
        xdg-desktop-portal-gtk
        xdg-desktop-portal-termfilechooser
      ];
      config = {
        common = {
          default = [ "gtk" ];
          "org.freedesktop.impl.portal.FileChooser" = "termfilechooser";
          "org.freedesktop.impl.portal.Secret" = "oo7-portal";
        };
        hyprland = {
          default = [
            "hyprland"
            "gtk"
          ];
          "org.freedesktop.impl.portal.FileChooser" = "termfilechooser";
          "org.freedesktop.impl.portal.Secret" = "oo7-portal";
        };
      };
    };
  };

  fonts = {
    enableDefaultPackages = false;
    packages = with pkgs; [
      inter
      besley
      (iosevka-bin.override { variant = "SS04"; })
      ioskeley-mono.standard
      noto-fonts-monochrome-emoji
      nerd-fonts.symbols-only
      material-symbols
    ];
    fontDir = {
      enable = true;
      decompressFonts = true;
    };
    fontconfig = {
      enable = true;
      hinting = {
        enable = true;
        style = "medium";
        autohint = false;
      };
      subpixel = {
        lcdfilter = "light";
        rgba = "rgb";
      };
      allowBitmaps = false;
      includeUserConf = true;
      defaultFonts = {
        monospace = [ "Iosevka SS04" ];
        sansSerif = [ "Inter" ];
        serif = [ "Besley" ];
        emoji = [ "Noto Emoji" ];
      };
    };
  };

  system = {
    stateVersion = "26.05";
    nixos-init.enable = true;
    etc.overlay = {
      enable = true;
      mutable = true;
    };
  };
}
