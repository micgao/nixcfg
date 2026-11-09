{ config, utils, ... }:

let
  rootDevice = config.fileSystems."/".device;
  rootDeviceUnit = "${utils.escapeSystemdPath rootDevice}.device";
in
{
  imports = [ ../modules/persist.nix ];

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
      { path = "/var/lib/tailscale"; }
      # The mailbox's bare repo. It lives outside either home because two Unix
      # users cross it by push: micgao's home is 0700, so puck cannot traverse
      # a path inside it, and putting it in puck's home has the mirror problem.
      #
      # 2775 with a shared group, not 0755: the setgid bit makes files created
      # by either user inherit group `users`, so both can push. Without it, the
      # first user to push owns the new objects and the other is locked out.
      {
        path = "/srv/goodfellow";
        uid = 1000; # micgao; uid/gid here are integers, not names
        gid = 100; # users
        mode = "2775";
      }
      # Puck <-> Muse exchange. A child of the directory above, declared separately
      # because those settings apply to the path only, not what is created inside
      # it: `mkdir -p` inherits the umask and produced drwxr-sr-x, group r-x, and
      # Muse could not write. 2775 makes it reproducible rather than a hand-fix.
      {
        path = "/srv/goodfellow/link";
        uid = 1001; # puck
        gid = 100; # users
        mode = "2775";
      }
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
}
