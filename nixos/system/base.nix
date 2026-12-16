{ pkgs, ... }:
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

  environment.shells = with pkgs; [
    zsh
    nushell
  ];

  system = {
    stateVersion = "26.05";
    nixos-init.enable = true;
    etc.overlay = {
      enable = true;
      mutable = true;
    };
  };

  services = {
    envfs.enable = true;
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
