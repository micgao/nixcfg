# VPS in Beauharnois (OVH, ~$5/mo) — the succession trial's second platform.
# See ./README.md for the why and the install procedure, and the succession
# repo (thread.md, DESIGN.md) for the trial this box serves.
#
# Minimal server host on purpose: no desktop, no desktop peripherals, one
# disk. The candidate App Servers and driver it used to run are retired
# (see the note at the bottom of this file).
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
    ./letta-local.nix
    ./disko.nix
    (modulesPath + "/profiles/qemu-guest.nix")
    inputs.disko.nixosModules.disko
  ];

  nixpkgs.hostPlatform = "x86_64-linux";
  nixpkgs.overlays = [ inputs.self.overlays.default ]; # pkgs.letta-patched
  nix.settings.experimental-features = [ "nix-command" "flakes" ];

  boot = {
    # BIOS/legacy boot: /sys/firmware/efi is absent on this box, so
    # systemd-boot has no door. grub on the GPT BIOS-boot partition.
    # disko sets grub.devices from the EF02 partition; do not set it again.
    loader.grub.enable = true;
    # No wipe-root / ephemeral pattern here: candidate state is the box's value,
    # and a plain ext4 root keeps it across reboots (see ./disko.nix).
  };

  # Root mount by physical partition path: bios-boot is partition 1, root is
  # partition 2 (disko partitions in declaration order). The by-label device
  # hung the first boot forever — physical paths just exist.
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
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFNDyQFISrBF9Rgk21x7q47BT+Yt4lhxam7CLjOychkn skye"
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

  # The succession trial apparatus is retired: the candidate App
  # Servers and the heartbeat driver are off. The module stays imported so the
  # switch can be flipped back; further tests use a local letta backend.
  services.succession-candidates.enable = false;

  environment.systemPackages = with pkgs; [
    git
    jq
    vim
    letta-patched
    inputs.llm-agents.packages.${system}.herdr-core
    # On-box staging/driver scripts run `node -e` (the apparatus's transport
    # contract); the driver unit above pins its own nodejs_22 regardless.
    nodejs_22
  ];
}
