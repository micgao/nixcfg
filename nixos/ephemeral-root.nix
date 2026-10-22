{ config, utils, ... }:

let
  rootDevice = config.fileSystems."/".device;
  rootDeviceUnit = "${utils.escapeSystemdPath rootDevice}.device";
in
{
  imports = [ ./persist.nix ];

  # See docs/storage.md#the-ephemeral-root
  boot.initrd.systemd.services.wipe-root = {
    description = "Recreate the root subvolume empty";
    wantedBy = [ "initrd-root-device.target" ];
    requires = [ rootDeviceUnit ];
    after = [ rootDeviceUnit ];
    before = [ "sysroot.mount" ];
    unitConfig.DefaultDependencies = false;
    serviceConfig.Type = "oneshot";
    script = ''
      mkdir -p /wipe-root
      mount -t btrfs -o subvolid=5 ${rootDevice} /wipe-root
      if [ -e /wipe-root/root ]; then
        btrfs subvolume delete --recursive /wipe-root/root
      fi
      btrfs subvolume create /wipe-root/root
      umount /wipe-root
    '';
  };

  # See docs/storage.md#persist-mounts-in-the-initrd
  fileSystems."/persist".neededForBoot = true;

  # See docs/storage.md#what-persists
  persist = {
    directories = [
      { path = "/var/log"; }
      {
        path = "/root";
        mode = "0700";
      }
      {
        path = "/userborn";
        bind = false;
      }
      {
        path = "/sops-nix";
        mode = "0700";
        bind = false;
      }
    ];
    # See docs/storage.md#machine-id-first-boot
    files = [
      {
        path = "/etc/machine-id";
        content = "uninitialized\n";
        mode = "0444";
      }
    ];
  };

  # See docs/storage.md#journal-without-copy-on-write
  boot.initrd.systemd.tmpfiles.settings.persist-journal."/sysroot/persist/var/log/journal" = {
    d.mode = "2755";
    h.argument = "+C";
  };

  # See docs/storage.md#machine-id-first-boot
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

  zramSwap = {
    enable = true;
    memoryPercent = 50;
    priority = 100;
  };
}
