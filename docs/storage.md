# Storage and persistence

`/home`, `/nix` and `/persist` keep their state. `/` is recreated empty on
every boot, and anything else survives only if it has a `persist` entry.

## Disk layout

| Disk (`/dev/disk/by-id/nvme-…`) | Partition | Holds |
| --- | --- | --- |
| `Samsung_SSD_970_EVO_Plus_1TB_S59ANS0N601485A` (disk1) | 512M ESP | `/boot` |
| | rest | half of the RAID0 btrfs |
| `Samsung_SSD_970_EVO_Plus_1TB_S6S1NS0T410131D` (disk2) | whole disk | other half; subvolumes `home`, `nix`, `persist` |
| `SKHynix_HFS256GD9TNI-L2B0B_CS04N5942136C771T` (ephemeral) | whole disk | btrfs, subvolume `root` → `/` |

All subvolumes use `compress=zstd,noatime,ssd`. Swap is zram only.

Disk modules live in `nixos/storage/`: the Samsungs in `disko-config.nix`,
the SK Hynix in `disko-ephemeral.nix`,
so the SK Hynix can be reformatted without touching the RAID0
([install.md](install.md#reformatting-the-ephemeral-disk)).

disko has no multi-device btrfs, so disk1's second partition has no
`content`, and disk2's `mkfs.btrfs` gets it as an extra device in
`extraArgs` (`-d raid0 -m raid0`). disko handles disks in attribute-name
order, so `disk1` must sort before `disk2`.

**Risk:** RAID0 has no redundancy. If either Samsung dies, `/home`, `/nix` and
`/persist` are gone. Backups are in [backups.md](backups.md). If the SK
Hynix dies, nothing is lost but the system won't boot until it is replaced.

## The ephemeral root

`wipe-root` (`ephemeral-root.nix`) runs in the initrd before `sysroot.mount`:
it mounts the btrfs top level, deletes the `root` subvolume recursively
(systemd creates nested ones like `/var/lib/machines`) and creates it again
empty. Nothing is snapshotted, so a file lost at reboot is gone. Other
subvolumes on that disk are left alone.

In practice:

- edits to `/etc` (a mutable overlay whose upper layer is on `/`) are lost;
- `/tmp` starts empty, so `boot.tmp.cleanOnBoot` isn't needed;
- `/var/lib/*` is wiped: Wi-Fi networks and system libvirt VMs are not kept,
  on purpose. User-session VMs (`~/.local/share/libvirt`) are. The exception
  is `/var/lib/systemd/timers`, which is persisted (see the table below) so
  `Persistent=true` timers can catch up after downtime.

To see what will be lost: `sudo find / -xdev -type f -newermt '-1 hour'`, and
`sudo ls -la /.rw-etc/upper` for `/etc`.

## Persistence (`persist.nix`)

`nixos/modules/persist.nix` defines the options; host entries are in
`nixos/storage/ephemeral-root.nix`.

`persist.directories` and `persist.files`: each entry is stored at
`/persist<path>` and bind-mounted over `<path>`. Options: `path`, `mode`
(`"0755"`), `uid`/`gid` (`0`); directories have `bind` (default `true`;
`false` only creates the directory under `/persist`), files have `content`
(written only when the file is first created).

It is built only from initrd units (tmpfiles for the sources, mounts for the
binds), because `nixos-init` and the `/etc` overlay replace activation scripts.
It relies on systemd in stage 1, which is the only initrd since nixpkgs removed
scripted stage 1 and `boot.initrd.systemd.enable` with it (NixOS 26.11), so
there is nothing to enable or assert.
Ids are numeric because the initrd has no passwd database, and userborn
allocates ids dynamically, so a path owned by a non-root user needs that user's
`uid`/`gid` pinned in `users.users`.

## Shared tree

`/srv/goodfellow` is worked in by both `micgao` and `puck`, so `goodfellow` is the
group of the tree and of `repos/`. Three things make a new file writable by both:

- setgid directories pass the group down, and new subdirectories inherit setgid;
- micgao's umask, set for shells and for the user manager, keeps group write;
- Git's `sharedRepository` covers its own objects, which ignore the umask.

Git is configured through an `includeIf` on the path, so no repository's own config
needs editing. `git config` shows the value only from inside such a repository.

`link/` and `mailbox/` stay in group `users` because `muse` writes there.
The rules touch those directories only, never recursively: recursion would widen
private files, and rewriting every inode in the tree delays boot. Content created
before this needs a one-time repair, which must skip muse's repositories.

The initrd persist entries and the tmpfiles rules set the same ownership. The
first runs at boot and the second at `switch`, so both must agree.

## What persists

| Entry | Why |
| --- | --- |
| `/var/log` | logs and the journal |
| `/var/lib/tailscale` | node identity, avoiding reauthentication after reboot |
| `/var/lib/systemd/timers` | last-trigger stamps; without them `Persistent=true` timers (puck-heartbeat, puck-letters, btrbk, fstrim) never catch up a slot missed while the machine was off |
<<<<<<< HEAD
| `/persist/puck` (`0700`, puck:users, `bind = false`) | puck's home itself, declared so the directory is created under /persist with his owner and mode ([below](#pucks-home)) |
=======
| `/var/lib/slork-chat` (`0700`, micgao) | Slork chat state and thread registry |
>>>>>>> puck/slork-chat
| `/root` (`0700`) | root's home |
| `/persist/userborn` (`bind = false`) | userborn's `passwd`, `group`, `shadow`, `subuid`, `subgid` (`passwordFilesLocation`), keeping uid/gid allocation stable |
| `/persist/sops-nix` (`0700`, `bind = false`) | the sops machine key ([secrets.md](secrets.md)) |
| `/etc/machine-id` (file, `0444`) | a stable machine id |

## Puck's home

puck's home is `/persist/puck`: the directory itself, flat under `/persist`
beside `userborn` and `sops-nix`. It is declared in `ephemeral-root.nix` with
`bind = false` — the form those two use — so the initrd creates it under
`/persist` with puck's owner and mode; nothing is bound over it, and the
runtime points straight at the storage. The address is the backing address
rather than the canonical `/var/lib` one the rest of the house uses —
Michael's choice, for one less moving part.

`createHome` is off: the cutover copy below creates the directory with the old
home's exact owner, mode and ACLs, and nothing in stage 2 should conjure an
empty home before that copy exists. No entry re-asserts the mode at boot,
either: the mode and any ACLs (micgao's read access) are whatever the copy
carried, and stay as they are set.

### Moving it from `/home/puck`

A one-time cutover, run by hand. The old `/home/puck` stays as the fallback, so
nothing below deletes it.

1. While Puck still runs, make the first copy, which is the slow one:

   ```sh
   sudo rsync -aHAXS --numeric-ids /home/puck/ /persist/puck/
   ```

   `-A` keeps the ACLs and `--numeric-ids` keeps puck's uid and group ids.
2. Stop everything that writes the home: the door timers and their jobs, the two
   Letta units, and puck's user manager, which holds its user units and timers.

   ```sh
   sudo systemctl stop puck-heartbeat.timer puck-letters.timer
   sudo systemctl stop puck-heartbeat.service puck-letters.service \
     puck-listener.service letta-server.service user@1001.service
   pgrep -u puck -a          # must print nothing; end any puck-shell or sudo -u puck
   ```

3. Copy what changed since step 1, and check that nothing differs:

   ```sh
   sudo rsync -aHAXS --numeric-ids --delete /home/puck/ /persist/puck/
   sudo rsync -aHAXSn --numeric-ids --delete -i /home/puck/ /persist/puck/   # no output
   date -Is                  # note it: the cutover time for the check in step 6
   ```

4. In the copy, fix absolute `/home/puck` paths in what runs: puck's user units and
   their `default.target.wants`/`timers.target.wants` symlinks, the scripts in `bin/`
   and `.local/bin/`, env files and config under `.config/`, `.letta/settings*.json`,
   and the nix profile symlink in `.local/state/nix/`. Leave transcripts, memory and
   logs alone; they are history. Nothing breaks if a path is missed, because the old
   home is still there. That is the danger: the unit reads and writes the stale
   copy without failing.

   ```sh
   sudo grep -rlI /home/puck /persist/puck/{bin,.local/bin,.config,.ssh} \
     /persist/puck/.letta/settings.json /persist/puck/.letta/settings.local.json
   sudo find /persist/puck -xdev -type l -lname '/home/puck/*'
   ```

5. `sudo nixos-rebuild boot --flake .`, then reboot.
6. Check:

   ```sh
   getent passwd puck                              # home is /persist/puck
   findmnt -T /persist/puck                # covered by the /persist mount
   systemctl status letta-server puck-listener
   systemctl list-timers 'puck-*'
   sudo systemctl --user -M puck@ --failed          # puck's user units
   sudo find /home/puck -xdev -newermt '<time from step 3>' | head   # anything still writing the old home
   ```

The last check should print nothing, even after a day of timers. It catches only
writers: something that still reads the old home leaves no trace, which is why
step 4 matters. Until the check stays empty, leave `/home/puck` alone. To roll back, boot the previous generation; it uses
`/home/puck`, which lacks anything Puck wrote after the cutover.

## Boot and shutdown ordering

Non-obvious fixes. Test changes with `nixos-rebuild boot` and a reboot.

### `/persist` mounts in the initrd

`fileSystems."/persist".neededForBoot = true`, so userborn and sops-nix never
run before `/persist` is mounted and write into the empty directory on `/`.

### Bind mounts

Each bind is ordered after `systemd-tmpfiles-setup-sysroot.service` (which
creates the sources) without `Requires=`: that unit conflicts with
`initrd-switch-root.target`, so requiring it would unmount the binds just
before switch-root. `x-initrd.mount` keeps stage 2 from unmounting them.

### `machine-id` first boot

The persisted file starts as `uninitialized`, so systemd treats the first boot
as first boot and `systemd-machine-id-commit` writes the new id through the
bind (machine-id(5)). `environment.etc.machine-id` is an empty file so the bind
has a target in the overlay. The commit unit is limited to
`ConditionFirstBoot=true` and `ConditionPathIsMountPoint=/etc/machine-id`
(the leading `""` resets upstream's conditions, which would rerun it on every
boot).

### Journal without copy-on-write

systemd sets `+C` on the journal only in stage 2, after the first journal file
exists. An initrd tmpfiles rule sets it on `/sysroot/persist/var/log/journal`
first.

### `/var/log` at shutdown

Stage 2 can't see `x-initrd.mount` on the `/var/log` bind, so it adds
`Conflicts=umount.target`, and the unmount fails because journald still holds
the journal. A drop-in sets `DefaultDependencies=no` and leaves it to
`systemd-shutdown`. `/var/log` is not `neededForBoot`: that would mount it
before tmpfiles creates the source and sets `+C`.

## Adding a persisted path

Add an entry in `nixos/storage/ephemeral-root.nix`, e.g.
`{ path = "/var/lib/iwd"; mode = "0700"; }`, then `nixos-rebuild boot` and
reboot (binds are made in the initrd). Existing data is not copied; move it to
`/persist<path>` first. For `DynamicUser` services, persist
`/var/lib/private` (`0700`) or a subdirectory of it.
