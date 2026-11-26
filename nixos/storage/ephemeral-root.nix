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
      # systemd's last-trigger stamps for Persistent=true timers. Without them a
      # wiped root makes every boot look like the first, and the catch-up of a
      # slot missed while the machine was off never happens. Added for
      # puck-heartbeat/puck-letters (nixos/ai/puck-door.nix). It also gives the
      # existing Persistent timers (btrbk, fstrim) their catch-up back.
      { path = "/var/lib/systemd/timers"; }
      # Client state; must match the tmpfiles rule in ai/slork-chat.nix.
      {
        path = "/var/lib/slork-chat";
        inherit (config.users.users.micgao) uid;
        inherit (config.users.groups.users) gid;
        mode = "0700";
      }
      # Muse gadget state: identity, pairing and SDK token. Without this,
      # a reboot wipes / and unpairs the device (see docs/musegadget.md).
      # Mode 0700, root-owned: the pairing holds device tokens.
      { path = "/var/lib/musegadget"; mode = "0700"; }
      # Outside either home because both are 0700. Ownership here must match
      # system/goodfellow.nix. See docs/storage.md#shared-tree
      {
        path = "/srv/goodfellow";
        inherit (config.users.users.micgao) uid;
        inherit (config.users.groups.goodfellow) gid;
        mode = "2775";
      }
      # Puck <-> Muse exchange. A child of the directory above, declared separately
      # because those settings apply to the path only, not what is created inside
      # it: `mkdir -p` inherits the umask and produced drwxr-sr-x, group r-x, and
      # Muse could not write. 2775 makes it reproducible rather than a hand-fix.
      {
        path = "/srv/goodfellow/link";
        inherit (config.users.users.puck) uid;
        inherit (config.users.groups.users) gid;
        mode = "2775";
      }
      # Declared for the mode: the parent's settings do not reach what is created in it.
      {
        path = "/srv/goodfellow/repos";
        inherit (config.users.users.micgao) uid;
        inherit (config.users.groups.goodfellow) gid;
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
      # Puck's home lives directly under /persist (nixos/system/users.nix).
      # Declared bind=false so the directory is created under /persist with
      # his owner and mode instead of by hand: without this entry the
      # 2026-11-25 boot found no /persist/puck at all, and his units failed
      # on the missing path.
      {
        path = "/puck";
        inherit (config.users.users.puck) uid;
        inherit (config.users.groups.users) gid;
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
