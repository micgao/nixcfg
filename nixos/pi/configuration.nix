# Raspberry Pi 4B — the house box. See docs/pi.md
#
# Installed over SSH with nixos-anywhere (see ./README.md); the SD card layout
# lives in ./disko.nix. Wi-Fi credentials come from sops, never from this file.
{
  inputs,
  config,
  pkgs,
  ...
}:
let
  # The Stage 1 poller. Deliberately dumb: gather facts, write JSON, exit.
  # Everything interesting (what the facts mean) happens on the desktop.
  houseMetrics = pkgs.writeShellApplication {
    name = "house-metrics";
    runtimeInputs = with pkgs; [
      coreutils
      procps
    ];
    text = ''
      set -euo pipefail
      out=/var/lib/house/state.json
      mkdir -p "$(dirname "$out")"

      tmp="$(mktemp)"
      printf '{\n' > "$tmp"
      printf '  "generated": "%s",\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$tmp"
      printf '  "hostname": "%s",\n' "$(hostname)" >> "$tmp"
      printf '  "uptime_s": %s,\n' "$(cut -d. -f1 /proc/uptime)" >> "$tmp"
      printf '  "load": [%s],\n' "$(cut -d' ' -f1-3 /proc/loadavg | tr ' ' ',')" >> "$tmp"

      # Pi temperature, if the board exposes it.
      if [ -r /sys/class/thermal/thermal_zone0/temp ]; then
        printf '  "temp_c": %s,\n' "$(($(cat /sys/class/thermal/thermal_zone0/temp) / 1000))" >> "$tmp"
      fi

      printf '  "mem": { "total_kb": %s, "available_kb": %s },\n' \
        "$(awk '/^MemTotal:/{print $2}' /proc/meminfo)" \
        "$(awk '/^MemAvailable:/{print $2}' /proc/meminfo)" >> "$tmp"

      printf '  "disk": { "total_kb": %s, "used_kb": %s }\n' \
        "$(df -k /var/lib/house | awk 'NR==2{print $2}')" \
        "$(df -k /var/lib/house | awk 'NR==2{print $3}')" >> "$tmp"

      printf '}\n' >> "$tmp"

      mv "$tmp" "$out"
    '';
  };
in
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
  # Mirrors the live Debian box (docs/id-migration-report-2026-11-26.md).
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

  systemd.services.house-metrics = {
    description = "Collect house facts for goodfellow";
    serviceConfig = {
      Type = "oneshot";
      ExecStart = "${houseMetrics}/bin/house-metrics";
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
