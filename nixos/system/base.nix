{ config, pkgs, ... }:
{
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

  system = {
    stateVersion = "26.05";
    nixos-init.enable = true;
    etc.overlay = {
      enable = true;
      mutable = true;
    };
  };

  services = {
    protonmail-bridge = {
      enable = true;
      path = with pkgs; [
        pass
        oo7
      ];
    };
    resolved.enable = true;
    dbus = {
      enable = true;
      implementation = "broker";
    };
  };
}
