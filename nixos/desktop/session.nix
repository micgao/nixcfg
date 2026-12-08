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

  xdg = {
    directories.enable = true;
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

  services = {
    xserver = {
      videoDrivers = [ "nvidia" ];
      xkb = {
        model = "pc105";
        layout = "us,ca";
      };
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
    udisks2 = {
      enable = true;
      mountOnMedia = true;
    };
  };

  programs = {
    foot.enable = true;
    obs-studio.enable = true;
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
    hyprland = {
      enable = true;
      package = inputs.hyprland.packages.${system}.hyprland;
      portalPackage = inputs.hyprland.packages.${system}.xdg-desktop-portal-hyprland;
    };
    dconf.enable = true;
  };
}
