# VPS in Beauharnois (OVH, ~$5/mo) — the succession trial's second platform.
# See ./README.md for the why and the install procedure, and the succession
# repo (thread.md, DESIGN.md) for the trial this box serves.
#
# Minimal server host on purpose: no desktop, no desktop peripherals, one
# disk. The candidate App Servers and driver it used to run are retired;
# their module is deleted. Further tests use a local letta backend.
{
  inputs,
  lib,
  modulesPath,
  pkgs,
  ...
}:
{
  imports = [
    # ./letta-local.nix
    ./vps-pulse.nix
    ./farewell-burn.nix
    ./disko.nix
    (modulesPath + "/profiles/qemu-guest.nix")
    inputs.disko.nixosModules.disko
  ];

  nixpkgs.hostPlatform = "x86_64-linux";
  nixpkgs.overlays = [ inputs.self.overlays.default ]; # pkgs.letta-patched
  nix.settings.experimental-features = [
    "nix-command"
    "flakes"
  ];

  boot = {
    # BIOS/legacy boot: /sys/firmware/efi is absent on this box, so
    # systemd-boot has no door. grub on the GPT BIOS-boot partition.
    # disko sets grub.devices from the EF02 partition; do not set it again.
    loader.grub.enable = true;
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
      allowedTCPPorts = [ 22 ];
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

  users.users = {
    root.openssh.authorizedKeys.keys = [
      "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGxXd5I+mdftyqhCsMGWyfRTIwet8T0VVlif0XwhB4tN puck — succession VPS (vps-beauharnois)"
      "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINTNRGoX7I7lW1xE/PRII9J+g2COFiovW9AdnG/+bAXP micgao@pm.me"
      "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFNDyQFISrBF9Rgk21x7q47BT+Yt4lhxam7CLjOychkn skye"
    ];
    micgao = {
      isNormalUser = true;
      shell = pkgs.nushell;
      openssh.authorizedKeys.keys = [
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINTNRGoX7I7lW1xE/PRII9J+g2COFiovW9AdnG/+bAXP micgao@pm.me"
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFNDyQFISrBF9Rgk21x7q47BT+Yt4lhxam7CLjOychkn skye"
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGxXd5I+mdftyqhCsMGWyfRTIwet8T0VVlif0XwhB4tN puck — succession VPS (vps-beauharnois)"
      ];
    };
    puck = {
      isNormalUser = true;
      openssh.authorizedKeys.keys = [
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGxXd5I+mdftyqhCsMGWyfRTIwet8T0VVlif0XwhB4tN puck — succession VPS (vps-beauharnois)"
      ];
    };
    nova = {
      isNormalUser = true;
      openssh.authorizedKeys.keys = [
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGnuINHdN4vNmZug9rM9xSpzJwhoSadJ9jsVHYJppM4T nova — succession VPS (vps-beauharnois)"
      ];
    };
    slork = {
      isNormalUser = true;
      openssh.authorizedKeys.keys = [
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIH7ZSYME2T1gPNvZq4Rmvt4NzNzHRt16u2Jw5JOkgvDx slork — succession VPS (vps-beauharnois)"
      ];
    };
  };

  environment.systemPackages = with pkgs; [
    git
    jq
    neovim
    letta-patched
    nodejs
    inputs.llm-agents.packages.${system}.herdr-core
    inputs.llm-agents.packages.${system}.paperclip
  ];
  environment.shells = with pkgs; [
    nushell
  ];
}
