# VPS in Beauharnois (OVH, ~$5/mo) — the succession trial's second platform.
# See ./README.md for the why and the install procedure, and the succession
# repo (thread.md, DESIGN.md) for the trial this box serves.
#
# Minimal server host on purpose: no desktop, no desktop peripherals, one disk,
# four candidate App Servers on loopback (see ../ai/succession-candidates.nix),
# and the driver, which runs on this box and talks to them over loopback only.
{
  inputs,
  config,
  pkgs,
  ...
}:
{
  imports = [
    ../ai/succession-candidates.nix
    ./disko.nix
    inputs.disko.nixosModules.disko
  ];

  nixpkgs.hostPlatform = "x86_64-linux";

  boot = {
    # BIOS/legacy boot — verified on the box 2026-11-23: /sys/firmware/efi is
    # absent, so systemd-boot has no door. grub on the GPT BIOS-boot partition.
    loader.grub = {
      enable = true;
      device = "/dev/sda";
    };
    # No wipe-root / ephemeral pattern here: candidate state is the box's value,
    # and a plain ext4 root keeps it across reboots (see ./disko.nix).
  };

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
    ];
    puck = {
      # The house sprite reads the trial's records and runs the readiness
      # sweeps; the candidates themselves are reachable only by the driver
      # on this box.
      isNormalUser = true;
      openssh.authorizedKeys.keys = [
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGxXd5I+mdftyqhCsMGWyfRTIwet8T0VVlif0XwhB4tN puck — succession VPS (vps-beauharnois)"
      ];
    };
  };

  services.succession-candidates.enable = true;

  # The driver: same binary, one instance, talks to the candidates over
  # loopback. Phase A can also drive by hand from Michael's desktop over SSH.
  systemd.services.succession-driver = {
    description = "Succession trial heartbeat driver";
    wantedBy = [ "multi-user.target" ];
    after = [ "succession-m3.service" "succession-m31.service" "succession-spark.service" "succession-neon.service" ];
    serviceConfig = {
      Type = "simple";
      User = "succession";
      Group = "succession";
      Environment = "LETTA_DISABLE_SESSION_PERSIST=1";
      # EDIT ME / PENDING: the daemon's OVH target list (loopback ports instead
      # of Fly 6PN .internal hosts) is part of Caliper's platform adapter,
      # not yet built — see the succession room, 2026-11-23. This unit declares
      # the shape it will fill; the command line lands with the adapter.
      ExecStart = "${pkgs.letta-patched}/bin/letta driver daemon";
      Restart = "on-failure";
      RestartSec = 10;
    };
  };

  environment.systemPackages = with pkgs; [
    git
    jq
    vim
  ];
}
