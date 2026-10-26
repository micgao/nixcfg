# See docs/backups.md
{
  config,
  lib,
  pkgs,
  ...
}:

let
  # Off until the repository secret exists: sops-nix fails every secret,
  # passwords included, when one is missing from secrets.yaml.
  offsite = false;

  pool = "/mnt/pool";
  snapshots = "${pool}/snapshots";
  subvolumes = {
    home = "/home";
    persist = "/persist";
  };

  rusticBackup = pkgs.writeShellApplication {
    name = "rustic-backup";
    runtimeInputs = [ pkgs.rustic ];
    text = ''
      ${lib.concatMapAttrsStringSep "\n" (name: path: ''
        snap=$(find ${snapshots} -mindepth 1 -maxdepth 1 -name '${name}.*' | sort | tail -n 1)
        if [ -z "$snap" ]; then
          echo "no btrbk snapshot of ${path} in ${snapshots}" >&2
          exit 1
        fi
        rustic backup --as-path ${path} "$snap"
      '') subvolumes}
      rustic forget --prune
    '';
  };
in
lib.mkMerge [
  {
    fileSystems.${pool} = {
      inherit (config.fileSystems."/home") device fsType;
      options = [
        "subvolid=5"
        "compress=zstd"
        "noatime"
        "ssd"
      ];
    };

    systemd.services.btrbk-btrbk = {
      unitConfig.RequiresMountsFor = pool;
      serviceConfig.ExecStartPre = "+${pkgs.coreutils}/bin/mkdir -p ${snapshots}";
    };

    services.btrbk.instances.btrbk = {
      onCalendar = "hourly";
      settings = {
        timestamp_format = "long";
        snapshot_preserve_min = "2d";
        snapshot_preserve = "48h 14d 4w";
        volume.${pool} = {
          snapshot_dir = "snapshots";
          subvolume = lib.mapAttrs (_: _: { }) subvolumes;
        };
      };
    };
  }

  (lib.mkIf offsite {
    sops.secrets."rustic/env" = { };

    environment.systemPackages = [ pkgs.rustic ];

    environment.etc."rustic/rustic.toml".source = (pkgs.formats.toml { }).generate "rustic.toml" {
      backup = {
        exclude-if-present = [
          "CACHEDIR.TAG"
          ".nobackup"
        ];
        globs = [
          "!**/.cache"
          "!**/.local/share/Steam"
          "!**/.local/share/Trash"
          "!**/.local/share/libvirt/images"
          "!**/.ollama/models"
        ];
      };
      forget = {
        keep-hourly = 24;
        keep-daily = 14;
        keep-weekly = 8;
        keep-monthly = 24;
      };
    };

    systemd.services.rustic-backup = {
      description = "Copy the latest btrbk snapshots off the machine with rustic";
      after = [
        "network-online.target"
        "btrbk-btrbk.service"
      ];
      wants = [ "network-online.target" ];
      unitConfig.RequiresMountsFor = pool;
      serviceConfig = {
        Type = "oneshot";
        ExecStart = lib.getExe rusticBackup;
        EnvironmentFile = config.sops.secrets."rustic/env".path;
        Nice = 19;
        IOSchedulingClass = "idle";
      };
    };

    systemd.timers.rustic-backup = {
      wantedBy = [ "timers.target" ];
      timerConfig = {
        OnCalendar = "0/4:30";
        OnStartupSec = "1h";
        RandomizedDelaySec = "10min";
      };
    };
  })
]
