{
  inputs,
  lib,
  modulesPath,
  pkgs,
  ...
}:
{
  imports = [
    ./disko.nix
    ./gradient.nix
    (modulesPath + "/profiles/qemu-guest.nix")
    inputs.disko.nixosModules.disko
    inputs.gradient.nixosModules.default
  ];

  nixpkgs.hostPlatform = "x86_64-linux";
  nixpkgs.overlays = [ inputs.self.overlays.default ];
  nix.settings.experimental-features = [
    "nix-command"
    "flakes"
  ];

  boot.loader.grub.enable = true;

  fileSystems."/".device = lib.mkForce "/dev/sda2";

  networking = {
    hostName = "gradient";
    useDHCP = false;
    interfaces."ens18" = {
      useDHCP = false;
      ipv4.addresses = [
        {
          address = "10.37.1.30";
          prefixLength = 24;
        }
      ];
    };
    defaultGateway = "10.37.1.1";
    nameservers = [
      "10.37.1.1"
      "1.1.1.1"
    ];
    firewall = {
      enable = true;
      allowedTCPPorts = [
        22
        80
      ];
    };
  };

  time.timeZone = "America/Toronto";
  system.stateVersion = "25.11";

  services.openssh = {
    enable = true;
    settings = {
      PasswordAuthentication = false;
      KbdInteractiveAuthentication = false;
    };
  };

  services.tailscale.enable = true;

  services.qemuGuest.enable = true;

  users.users = {
    root.openssh.authorizedKeys.keys = [
      "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGxXd5I+mdftyqhCsMGWyfRTIwet8T0VVlif0XwhB4tN puck — succession VPS (vps-beauharnois)"
      "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINTNRGoX7I7lW1xE/PRII9J+g2COFiovW9AdnG/+bAXP micgao@pm.me"
      "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFNDyQFISrBF9Rgk21x7q47BT+Yt4lhxam7CLjOychkn skye"
    ];
    micgao = {
      isNormalUser = true;
      extraGroups = [ "wheel" ];
      shell = pkgs.nushell;
      openssh.authorizedKeys.keys = [
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINTNRGoX7I7lW1xE/PRII9J+g2COFiovW9AdnG/+bAXP micgao@pm.me"
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFNDyQFISrBF9Rgk21x7q47BT+Yt4lhxam7CLjOychkn skye"
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGxXd5I+mdftyqhCsMGWyfRTIwet8T0VVlif0XwhB4tN puck — succession VPS (vps-beauharnois)"
      ];
    };
  };

  security.sudo.wheelNeedsPassword = false;

  environment.systemPackages = with pkgs; [
    git
    jq
    neovim
  ];
  environment.shells = with pkgs; [
    nushell
  ];
}
