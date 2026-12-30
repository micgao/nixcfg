{ config, utils, ... }:

let
  rootDevice = config.fileSystems."/".device;
  rootDeviceUnit = "${utils.escapeSystemdPath rootDevice}.device";
in
{
  imports = [ ../modules/persist.nix ];

  boot.initrd.systemd.services.wipe-root = {
    description = "Recreate the root subvolume empty";
    wantedBy = [ "initrd-root-device.target" ];
    requires = [ rootDeviceUnit ];
    after = [ rootDeviceUnit ];
    before = [ "sysroot.mount" ];
    unitConfig.DefaultDependencies = false;
    serviceConfig = {
      Type = "oneshot";
      ExecStart = [
        "/bin/mkdir -p /wipe-root"
        "/bin/mount -t btrfs -o subvolid=5 ${rootDevice} /wipe-root"
        # - prefix: absent root subvolume on a fresh disk is not an error.
        "-/bin/btrfs subvolume delete --recursive /wipe-root/root"
        "/bin/btrfs subvolume create /wipe-root/root"
        "/bin/umount /wipe-root"
      ];
    };
  };

  fileSystems."/persist".neededForBoot = true;

  persist = {
    directories = [
      { path = "/var/log"; }
      { path = "/var/lib/tailscale"; }
      { path = "/var/lib/systemd/timers"; }
      {
        path = "/var/lib/colibri-bridge";
        bind = false;
        inherit (config.users.users.micgao) uid;
        inherit (config.users.groups.users) gid;
        mode = "0700";
      }
      {
        path = "/srv/goodfellow";
        inherit (config.users.users.micgao) uid;
        inherit (config.users.groups.goodfellow) gid;
        mode = "2775";
      }
      {
        path = "/root";
        mode = "0700";
      }
      {
        path = "/sops-nix";
        mode = "0700";
        bind = false;
      }
    ];
    files = [
      {
        path = "/etc/machine-id";
        content = "uninitialized\n";
        mode = "0444";
      }
    ];
  };

  boot.initrd.systemd.tmpfiles.settings.persist-journal."/sysroot/persist/var/log/journal" = {
    d.mode = "2755";
    h.argument = "+C";
  };

  environment.etc.machine-id = {
    text = "";
    mode = "0444";
  };

  systemd.services.systemd-machine-id-commit.unitConfig = {
    ConditionFirstBoot = [
      ""
      "true"
    ];
    ConditionPathIsMountPoint = "/etc/machine-id";
  };

  # See docs/storage.md#varlog-at-shutdown
  systemd.units."var-log.mount" = {
    overrideStrategy = "asDropin";
    text = ''
      [Unit]
      DefaultDependencies=no
    '';
  };
}
