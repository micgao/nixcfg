{ config, utils, ... }:

let
  # The "root" subvolume on the ephemeral disk, defined in disko-config.nix.
  rootDevice = config.fileSystems."/".device;
  rootDeviceUnit = "${utils.escapeSystemdPath rootDevice}.device";
in
{
  imports = [ ./persist.nix ];

  # Start every boot from an empty root subvolume, before sysroot.mount mounts
  # it. Delete recursively: systemd creates nested subvolumes such as
  # /var/lib/machines and /var/lib/portables, which a plain delete refuses.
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

  # Mount /persist in the initrd so it is already there when the real system
  # starts. Without this, userborn (which reads/writes /persist/userborn) can
  # run before the stage-2 mount and write into the tmpfs underneath it.
  fileSystems."/persist".neededForBoot = true;

  # Everything outside /home is stateless except what is listed here.
  persist = {
    directories = [
      { path = "/var/log"; }
      { path = "/root"; mode = "0700"; }
      # Read directly by userborn (services.userborn.passwordFilesLocation),
      # keeping uid/gid allocation stable across boots.
      { path = "/userborn"; bind = false; }
    ];
    # "uninitialized" makes the first boot generate an ID and
    # systemd-machine-id-commit write it through the bind mount; afterwards
    # the persisted ID is used as-is. See machine-id(5), First Boot Semantics.
    files = [
      { path = "/etc/machine-id"; content = "uninitialized\n"; mode = "0444"; }
    ];
  };

  # systemd's journal-nocow.conf sets +C only in stage 2, after the journal
  # flush has already created the first journal file. Set it on the persisted
  # directory in the initrd so new journal files inherit it from the start.
  boot.initrd.systemd.tmpfiles.settings.persist-journal."/sysroot/persist/var/log/journal" = {
    d.mode = "2755";
    h.argument = "+C";
  };

  # Bind target in the /etc overlay. Mirrors what nixpkgs does for an
  # immutable overlay (nixos/modules/system/etc/etc-activation.nix).
  environment.etc.machine-id = {
    text = "";
    mode = "0444";
  };

  # Upstream only conditions this unit on /etc being writable, which would
  # re-run the commit every boot. As nixpkgs does for the immutable overlay,
  # only commit on first boot; the empty entry resets upstream conditions.
  systemd.services.systemd-machine-id-commit.unitConfig = {
    ConditionFirstBoot = [ "" "true" ];
    ConditionPathIsMountPoint = "/etc/machine-id";
  };

  # /var/log is an initrd bind, but stage 2 only sees it via
  # mountinfo, where x-initrd.mount is invisible, so it adds
  # Conflicts=umount.target. journald keeps the journal open until
  # systemd-shutdown, so the unmount fails with "target is busy". Leave the
  # mount for systemd-shutdown's final pass instead.
  # Not fileSystems."/var/log".neededForBoot: that mount would run before
  # tmpfiles creates /persist/var/log and sets +C on the journal directory.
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
