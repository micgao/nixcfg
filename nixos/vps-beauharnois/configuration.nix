# VPS in Beauharnois (OVH, ~$5/mo) — the succession trial's second platform.
# See ./README.md for the why and the install procedure, and the succession
# repo (thread.md, DESIGN.md) for the trial this box serves.
#
# Minimal server host on purpose: no desktop, no desktop peripherals, one disk,
# four candidate App Servers on loopback (see ../ai/succession-candidates.nix),
# and the driver, which runs on this box and talks to them over loopback only.
{
  inputs,
  lib,
  modulesPath,
  pkgs,
  ...
}:
{
  imports = [
    ../ai/succession-candidates.nix
    ./disko.nix
    (modulesPath + "/profiles/qemu-guest.nix")
    inputs.disko.nixosModules.disko
  ];

  nixpkgs.hostPlatform = "x86_64-linux";
  nixpkgs.overlays = [ inputs.self.overlays.default ]; # pkgs.letta-patched
  nix.settings.experimental-features = [ "nix-command" "flakes" ];

  boot = {
    # BIOS/legacy boot — verified on the box 2026-11-23: /sys/firmware/efi is
    # absent, so systemd-boot has no door. grub on the GPT BIOS-boot partition.
    # disko sets grub.devices from the EF02 partition; do not set it again.
    loader.grub.enable = true;
    # No wipe-root / ephemeral pattern here: candidate state is the box's value,
    # and a plain ext4 root keeps it across reboots (see ./disko.nix).
  };

  # Root mount by physical partition path: bios-boot is partition 1, root is
  # partition 2 (disko partitions in declaration order). The by-label device
  # hung the first boot forever (2026-11-24) — physical paths just exist.
  fileSystems."/".device = lib.mkForce "/dev/sda2";

  networking = {
    hostName = "vps-beauharnois";
    useDHCP = false;
    interfaces."ens3".useDHCP = true;
    firewall = {
      enable = true;
      allowedTCPPorts = [ 22 ]; # candidates bind 127.0.0.1 only — nothing else crosses the wire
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

  users.users = {
    root.openssh.authorizedKeys.keys = [
      "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGxXd5I+mdftyqhCsMGWyfRTIwet8T0VVlif0XwhB4tN puck — succession VPS (vps-beauharnois)"
      "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINTNRGoX7I7lW1xE/PRII9J+g2COFiovW9AdnG/+bAXP micgao@pm.me"
    ];
    micgao = {
      isNormalUser = true;
      openssh.authorizedKeys.keys = [
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINTNRGoX7I7lW1xE/PRII9J+g2COFiovW9AdnG/+bAXP micgao@pm.me"
      ];
    };
    puck = {
      # The house sprite reads the trial's records and runs the readiness
      # sweeps; the candidates themselves are reachable only by the driver
      # on this box.
      isNormalUser = true;
      openssh.authorizedKeys.keys = [
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGxXd5I+mdftyqhCsMGWyfRTIwet8T0VVlif0XwhB4tN puck — succession VPS (vps-beauharnois)"
      ];
    };
    nova = {
      # The trial's operator: stages candidates, pulls the records, and
      # keeps the lane's books from the succession repo; reaches the
      # candidates only through the apparatus, same as everyone else.
      isNormalUser = true;
      openssh.authorizedKeys.keys = [
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGnuINHdN4vNmZug9rM9xSpzJwhoSadJ9jsVHYJppM4T nova — succession VPS (vps-beauharnois)"
      ];
    };
  };

  services.succession-candidates.enable = true;

  # The heartbeat driver is driver.mjs in the succession repo's apparatus
  # (Caliper's Queue Item 2), synced to /var/lib/succession/apparatus by
  # `stage --platform ovh` and configured by a daemon config the stager
  # generates at /var/lib/succession/driver/config.json. The unit stays
  # quietly off (condition unmet, not failed) until that config exists.
  systemd.tmpfiles.rules = [
    "d /var/lib/succession/driver 0750 succession succession -"
  ];

  systemd.services.succession-driver = {
    description = "Succession trial heartbeat driver";
    wantedBy = [ "multi-user.target" ];
    after = [
      "succession-m3.service"
      "succession-m31.service"
      "succession-spark.service"
      "succession-neon.service"
    ];
    unitConfig.ConditionPathExists = "/var/lib/succession/driver/config.json";
    serviceConfig = {
      Type = "simple";
      User = "succession";
      Group = "succession";
      WorkingDirectory = "/var/lib/succession/driver";
      # APPARATUS_COMMIT for the fire ledger (the box has no git checkout);
      # the file is written by the apparatus sync in stage --platform ovh.
      EnvironmentFile = "-/var/lib/succession/apparatus/apparatus.env";
      ExecStart = "${pkgs.nodejs_22}/bin/node /var/lib/succession/apparatus/driver.mjs daemon --config /var/lib/succession/driver/config.json --ledger /var/lib/succession/driver/fire-log.jsonl";
      Restart = "on-failure";
      RestartSec = 10;
    };
  };

  environment.systemPackages = with pkgs; [
    git
    jq
    vim
    letta-patched
    # On-box staging/driver scripts run `node -e` (the apparatus's transport
    # contract); the driver unit above pins its own nodejs_22 regardless.
    nodejs_22
  ];
}
