# Storage, partitioning and persistence

The system follows one rule: `/home` keeps its state, and the rest of the
system does not. `/` is recreated empty on every boot, and anything outside
`/home`, `/nix` and `/persist` survives only if it is listed in `persist`
(see [What persists](#what-persists)).

Files involved:

| File | Role |
| --- | --- |
| `nixos/disko-config.nix` | The two Samsung drives: ESP and the RAID0 btrfs |
| `nixos/disko-ephemeral.nix` | The SK Hynix drive: the btrfs that holds `/` |
| `nixos/ephemeral-root.nix` | Wipes `/` at boot, lists what persists, boot and shutdown fixes |
| `nixos/persist.nix` | The local `persist` module that bind-mounts `/persist/<path>` over `<path>` |

## Disk layout

| Disk (`/dev/disk/by-id/…`) | Partition | Filesystem | Mount point |
| --- | --- | --- | --- |
| `nvme-Samsung_SSD_970_EVO_Plus_1TB_S59ANS0N601485A` (disk1) | `-part1`, 512M, type EF00 | vfat, `umask=0077` | `/boot` |
| | `-part2`, rest of disk | half of the RAID0 btrfs | |
| `nvme-Samsung_SSD_970_EVO_Plus_1TB_S6S1NS0T410131D` (disk2) | `-part1`, whole disk | other half of the RAID0 btrfs | subvolumes `home` → `/home`, `nix` → `/nix`, `persist` → `/persist` |
| `nvme-SKHynix_HFS256GD9TNI-L2B0B_CS04N5942136C771T` (ephemeral) | `-part1`, whole disk | btrfs | subvolume `root` → `/` |

Swap is zram only (`zramSwap`, 50% of RAM, priority 100). There is no swap
partition.

### How the RAID0 is declared

disko has no first-class multi-device btrfs, so the RAID0 uses a trick.
disk1's second partition is declared with no `content`, so disko creates it
and leaves it empty. disk2's partition then runs `mkfs.btrfs` with extra
arguments that add disk1's partition as a second device:

```nix
extraArgs = [ "-f" "-d raid0" "-m raid0" "/dev/disk/by-id/…S59ANS0N601485A-part2" ];
```

Both data and metadata are striped. disk1 must therefore be partitioned
before disk2 is formatted. disko handles disks in attribute-name order, so
`disk1` comes before `disk2`; keep that if the disks are ever renamed.

All btrfs subvolumes use `compress=zstd,noatime,ssd`. zstd compression
saves space and writes, `noatime` avoids a metadata write on every read, and
`ssd` is what btrfs would pick on NVMe anyway.

### Risk

RAID0 has no redundancy. If either Samsung dies, `/home`, `/nix` and
`/persist` are all gone, and the ESP lives only on disk1. Backups are a TODO
(see [todo.md](todo.md)). Recovery is a [fresh install](install.md#fresh-install-on-this-hardware)
plus restoring from backup.

If the SK Hynix dies, no data is lost but there is no `/`, so the system
won't boot. Replace it, put the new id in `disko-ephemeral.nix`, and
[reformat it](install.md#reformatting-the-ephemeral-disk).

### Why the SK Hynix is separate

The SK Hynix was added after the RAID0 already existed. Keeping it in its own
disko file means it can be destroyed and reformatted declaratively without
disko touching the RAID0 (commands in [install.md](install.md#reformatting-the-ephemeral-disk)).
It holds nothing that has to survive a reboot, so losing it loses no data.

## The ephemeral root

`wipe-root` is a systemd service in the initrd (`ephemeral-root.nix`). On
every boot it:

1. waits for the root device (`after`/`requires` on its `.device` unit),
2. mounts the top level of that btrfs (`subvolid=5`) at `/wipe-root`,
3. deletes the `root` subvolume, if it exists, with
   `btrfs subvolume delete --recursive`,
4. creates a new, empty `root` subvolume, and unmounts,

all before `sysroot.mount` mounts `/`. The delete is recursive because
systemd creates nested subvolumes such as `/var/lib/machines` and
`/var/lib/portables`, which a plain delete refuses.

The old root is deleted, not snapshotted, so there is no way to get back a
file lost at reboot. Only the `root` subvolume is touched: any other
subvolume created on the SK Hynix would survive reboots.

What this means in practice:

- `/etc` is a mutable overlay (`system.etc.overlay.mutable`). Its writable
  layer is on `/`, so manual edits to `/etc` disappear at reboot.
- `/tmp` is on `/` and starts empty every boot, so `boot.tmp.cleanOnBoot`
  isn't needed.
- `/var/lib/*` is wiped. Saved Wi-Fi networks (`/var/lib/iwd`), systemd
  timer stamps and system-level libvirt VMs are not persisted, on purpose,
  and the same would go for bluetooth pairings if bluetooth were enabled
  (it isn't). Reconnecting to Wi-Fi after a reboot is accepted as
  the cost. VMs that must survive go in the user session
  (`~/.local/share/libvirt`).

## Persistence (`persist.nix`)

`persist.nix` defines two options, `persist.directories` and `persist.files`.
Each entry is stored at `/persist<path>` and bind-mounted over `<path>`.

It is built only from initrd units: `systemd-tmpfiles` creates the sources
and `boot.initrd.systemd.mounts` creates the binds, all before switch-root.
It cannot use activation scripts, because `system.nixos-init.enable` and the
`/etc` overlay replace them. The module asserts that `boot.initrd.systemd`
is enabled and that `/persist` is `neededForBoot`.

Options for every entry:

| Option | Default | Notes |
| --- | --- | --- |
| `path` | (required) | Absolute path on the running system |
| `mode` | `"0755"` | |
| `uid`, `gid` | `0` | Numeric only: the initrd has no passwd database |

Extra options:

- directories: `bind` (default `true`). With `false` the directory is only
  created under `/persist`, for programs that read `/persist/...` directly.
- files: `content` (default `""`), written only when the file is first
  created. The file's parent directory under `/persist` is created `0755`.

Numeric ids matter because userborn allocates ids dynamically
(`services.userborn.static = false`). Persisting something owned by a
non-root user needs that user to have a fixed `uid`/`gid` set in its
`users.users` entry.

## What persists

Besides `/home` and `/nix`, which are their own subvolumes:

| Entry | Why |
| --- | --- |
| `/var/log` (directory) | Logs and the journal survive reboots |
| `/root` (directory, `0700`) | root's home |
| `/persist/userborn` (directory) | userborn's `passwd`, `group`, `shadow`, `subuid`, `subgid` (`services.userborn.passwordFilesLocation`), which keeps uid/gid allocation stable across boots (see [userborn](#userborn)) |
| `/etc/machine-id` (file, `0444`) | A stable machine id (see below) |
| `/persist/sops-nix` (directory, `0700`, `bind = false`) | The sops-nix machine key, read from `/persist` directly (see [secrets.md](secrets.md)) |

Users themselves are declarative: `users.mutableUsers = false`, with the
password hashes in sops-nix secrets (see [secrets.md](secrets.md)).

## Boot and shutdown ordering

These are the non-obvious fixes in `ephemeral-root.nix` and `persist.nix`.
Change them carefully and test with `nixos-rebuild boot` and a reboot.

### `/persist` mounts in the initrd

`fileSystems."/persist".neededForBoot = true`. Without it, userborn can run
before the stage-2 mount of `/persist` and write its files into the empty
directory on `/`, where they are lost.

### Bind mounts

Each bind runs after `systemd-tmpfiles-setup-sysroot.service` (which creates
the sources) and before `initrd.target`, which requires it. That is ordering
only, with no `Requires=` on the tmpfiles unit: that unit conflicts with
`initrd-switch-root.target`, so requiring it would unmount the binds right
before switch-root. The binds carry `x-initrd.mount`, so stage 2 leaves them
alone at shutdown.

### `machine-id` first boot

The persisted file starts out containing `uninitialized`. On the first boot
systemd generates an id, and `systemd-machine-id-commit` writes it through
the bind mount into `/persist/etc/machine-id`. After that the persisted id is
used as is (see machine-id(5), "First Boot Semantics").

Two supporting pieces:

- `environment.etc.machine-id` is an empty `0444` file, so the bind has a
  target in the `/etc` overlay. This mirrors what nixpkgs does for an
  immutable overlay (`nixos/modules/system/etc/etc-activation.nix`).
- `systemd-machine-id-commit` is limited to `ConditionFirstBoot=true` and
  `ConditionPathIsMountPoint=/etc/machine-id`. Upstream only checks that
  `/etc` is writable, which would rerun the commit on every boot. The empty
  first value resets upstream's conditions.

### userborn

`passwordFilesLocation` is `/etc/userborn`, a bind-mounted directory,
rather than the default `/etc` with each file bind-mounted. userborn writes
a temporary file and renames it over the old one, which a bind-mounted file
refuses (`EBUSY`), and with `mutableUsers = false` its `ExecStartPre`
unmounts the top mount on each file, which would remove a persist bind. A
directory bind has neither problem. The nixpkgs module then symlinks
`/etc/passwd`, `group` and `shadow` into it and bind-mounts `subuid` and
`subgid` (newuidmap rejects symlinks). `nixos-rebuild switch` carries mounts
under `/etc` over to the new overlay.

### Journal without copy-on-write

systemd's `journal-nocow.conf` sets `+C` only in stage 2, after the journal
flush has already created the first journal file. An initrd tmpfiles rule
sets `+C` on `/sysroot/persist/var/log/journal` (mode `2755`) so every
journal file inherits it from the start.

### `/var/log` at shutdown

The `/var/log` bind is made in the initrd, but stage 2 only sees it through
mountinfo, where `x-initrd.mount` is invisible. So stage 2 adds
`Conflicts=umount.target`, and journald, which keeps the journal open until
`systemd-shutdown`, makes the unmount fail with "target is busy". A drop-in
sets `DefaultDependencies=no` on `var-log.mount` and leaves it for
`systemd-shutdown`'s final pass.

`/var/log` is deliberately not `neededForBoot`: that mount would run before
tmpfiles creates `/persist/var/log` and sets `+C` on the journal directory.

## Adding a persisted path

Add an entry to `persist` in `nixos/ephemeral-root.nix`. For example, if
saved Wi-Fi networks were ever wanted:

```nix
persist.directories = [
  # …
  { path = "/var/lib/iwd"; mode = "0700"; }
];
```

Then `sudo nixos-rebuild boot --flake .` and reboot, because the binds are
made in the initrd and `switch` does not apply them. Existing data is not
copied: move it into `/persist<path>` first if it should be kept.

For a path owned by a service user, pin that user's ids in the config
(`users.users.<name>.uid` and `users.groups.<name>.gid`) and use the same
numbers in the entry. userborn keeps ids stable across boots, but the
`persist` entry needs the number at build time.

Services using systemd's `DynamicUser` keep their `StateDirectory` in
`/var/lib/private/<name>`. Persist `/var/lib/private` (mode `0700`) or the
specific subdirectory; systemd fixes the ownership itself.

### Finding state that will be lost

Everything that will vanish at the next reboot is on the root subvolume. To
list it without crossing into `/home`, `/nix`, `/persist`, the binds or the
`/etc` overlay:

```sh
sudo find / -xdev -type f                       # everything on /
sudo find / -xdev -type f -newermt '-1 hour'    # only recent writes
sudo ls -la /.rw-etc/upper                      # changes to /etc (the overlay's writable layer)
```

If something important shows up, persist it.

## Room for `/home` snapshots

`/home` is its own subvolume, so it can be snapshotted on its own. A snapshot
on the RAID0 is not a backup, since it shares the same disks. Because
`wipe-root` only deletes the `root` subvolume, a separate subvolume on the
SK Hynix would survive reboots and could receive `btrfs send` streams of
`/home` snapshots, until that disk is reformatted. See [todo.md](todo.md).
