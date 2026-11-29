# Raspberry Pi 4B — the house box. Declared only: the live Pi runs Debian,
# not this config (see ./README.md). The SD card layout lives in ./disko.nix.
# Wi-Fi credentials come from sops, never from this file.
{
  inputs,
  config,
  lib,
  pkgs,
  ...
}:
{
  imports = [
    # Not sd-image-aarch64.nix: it hard-declares fileSystems."/" by label,
    # which collides with the mounts disko generates.
    inputs.disko.nixosModules.disko
    ./disko.nix
    inputs.nixos-hardware.nixosModules.raspberry-pi-4
    inputs.sops-nix.nixosModules.sops
  ];

  networking.hostName = "pi";

  # Pi 4B has no UEFI: firmware -> U-Boot -> extlinux.conf on the FAT /boot.
  # (Previously inherited from sd-image-aarch64.nix; now explicit.)
  boot.loader.grub.enable = false;
  boot.loader.generic-extlinux-compatible.enable = true;

  # Wi-Fi. The SSID is public; the key is not.
  # Fill in the SSID when you flash; the PSK lives in sops as `pi/wifi_psk`.
  # The Pi gets its own age key in the image, so it can decrypt without the
  # desktop's key ever reaching the card.
  sops = {
    defaultSopsFile = ../../secrets/secrets.yaml;
    age.keyFile = "/var/lib/sops-nix/key.txt";
    gnupg.sshKeyPaths = [ ];
    secrets."pi/wifi_psk" = { };
  };
  networking.wireless = {
    enable = true;
    networks."REPLACE_ME".pskRaw = "ext:${config.sops.secrets."pi/wifi_psk".path}";
  };

  services.openssh = {
    enable = true;
    settings = {
      PasswordAuthentication = false;
      PermitRootLogin = "no";
    };
  };

  # The account Puck reaches it through, with Puck's own key and no general sudo.
  users.users.puck = {
    isNormalUser = true;
    openssh.authorizedKeys.keys = [
      "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINqucFnUI5C8GoC4HughYclnvFGc9Qwl2mT6z8qxlS+a puck@XDDD household deploy"
    ];
  };

  # The alarm wire's two relay reads, and nothing else.
  security.sudo.extraRules = [
    {
      users = [ "puck" ];
      runAs = "root";
      commands =
        map
          (f: {
            command = "${pkgs.coreutils}/bin/cat /etc/household-relay/${f}";
            options = [ "NOPASSWD" ];
          })
          [
            "env"
            "config.json"
          ];
    }
  ];

  systemd.tmpfiles.rules = [
    "d /var/lib/house 0755 root root -"
  ];

  # The Stage 1 poller (pkgs.house-metrics): gather facts, write
  # JSON, exit. Everything interesting happens on the desktop.
  systemd.services.house-metrics = {
    description = "Collect house facts for goodfellow";
    serviceConfig = {
      Type = "oneshot";
      ExecStart = lib.getExe pkgs.house-metrics;
      User = "root";
    };
  };

  systemd.timers.house-metrics = {
    description = "Poll house facts every five minutes";
    wantedBy = [ "timers.target" ];
    timerConfig = {
      OnBootSec = "2min";
      OnUnitActiveSec = "5min";
      Persistent = true;
    };
  };

  # A Pi that installs things at runtime is a Pi that drifts. Keep it small.
  environment.systemPackages = with pkgs; [
    vim
    htop
  ];

  boot.zfs.forceImportRoot = false;

  system.stateVersion = "25.11";
}
