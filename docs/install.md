# Installing

The flake has one host, `XDDD`. Commands below assume the repo is the
current directory.

## Day to day

```sh
sudo nixos-rebuild switch --flake .   # build and activate now
sudo nixos-rebuild boot --flake .     # build and activate at next boot
nix flake update                      # bump every input in flake.lock
nix flake update hyprland             # bump one input
```

`--flake .` picks `nixosConfigurations.XDDD` because it matches the
hostname. `sudo` is sudo-rs; `run0` works too.

Use `boot` and reboot for anything that runs in the initrd: `persist`
entries, `wipe-root`, kernel and NVIDIA driver changes. `switch` cannot
re-run the initrd.

To roll back, pick an older generation in the systemd-boot menu (it keeps 5,
`configurationLimit`) or run `sudo nixos-rebuild switch --rollback`.

## Fresh install on this hardware

This wipes all three disks, `/home` and `/persist` included: back them up
first. Do it from the NixOS unstable minimal ISO, booted in UEFI mode.

1. Get online. Wi-Fi on the ISO: `iwctl`, `device list` for the interface
   name, then `station <interface> connect <SSID>`.
2. Get the repo:
   ```sh
   nix-shell -p git
   git clone https://github.com/micgao/nixcfg /tmp/nixcfg && cd /tmp/nixcfg
   ```
3. Check that the disk ids in `nixos/disko-config.nix` and
   `nixos/disko-ephemeral.nix` match the machine:
   `ls -l /dev/disk/by-id/ | grep nvme`. If not, see
   [Adapting to different hardware](#adapting-to-different-hardware).
4. Partition, format and mount everything at `/mnt`. `--flake` makes disko
   use both disko files together, the same way the system sees them:
   ```sh
   sudo nix --extra-experimental-features 'nix-command flakes' \
     run github:nix-community/disko/latest -- \
     --mode destroy,format,mount --flake .#XDDD
   ```
5. Install. Passwords are declarative (`users.mutableUsers = false`), so
   skip the root password prompt:
   ```sh
   sudo nixos-install --flake .#XDDD --no-root-passwd
   ```
   Before rebooting, put the machine's sops key in place, or nobody can log
   in (see [secrets.md](secrets.md)). Either restore the old one, or make
   a new one and re-encrypt with the personal key first:
   ```sh
   sudo install -d -m 0700 /mnt/persist/var/lib/sops-nix
   sudo install -m 0600 key.txt /mnt/persist/var/lib/sops-nix/key.txt
   ```
6. Reboot. `/` is wiped on this first boot like any other, which is fine:
   the system lives in `/nix` and the bootloader in `/boot`.
7. After logging in, reconnect Wi-Fi (`iwctl`, not persisted) and clone the
   repo somewhere in `/home`, since `/tmp/nixcfg` was on the ISO.

The original install (on a laptop, before the SK Hynix existed) was the same
two steps: a disko format, then `nixos-install --flake .`.

## Moving the disks to a new machine

This is how the system got onto the current desktop: the two Samsung drives
came out of a laptop running an earlier version of this config, and the
desktop booted from them without reformatting or reinstalling.

That works because nothing on the disks is tied to the old machine.
`/dev/disk/by-id` paths only matter when disko runs. The mounts disko
generates use GPT partition labels named `disk-<disk>-<partition>`, as
`/etc/fstab` shows:

```
/dev/disk/by-partlabel/disk-disk1-esp  /boot  vfat  umask=0077 0 2
/dev/disk/by-partlabel/disk-disk2-root /home  btrfs compress=zstd,noatime,ssd,subvol=home 0 0
```

btrfs finds its RAID0 members itself. Kernel names like `/dev/nvme0n1` are
not stable between machines (or boots), so nothing should refer to them.
Renaming a disk or partition in a disko file changes the label the config
expects, so the real partition has to be relabelled to match (for example
`sgdisk -c`) or the system won't find it at boot.

On the new machine:

1. Set the firmware to boot disk1, which has the ESP. systemd-boot also
   installs the removable-media fallback (`EFI/BOOT/BOOTX64.EFI`), so the
   firmware's boot menu finds it even without a boot entry. Running
   `sudo nixos-rebuild boot --flake . --install-bootloader` once afterwards
   adds a proper entry.
2. If the hardware differs (next section), make those changes and build
   them on the old machine before moving, so the first boot on the new one
   already has the right drivers.

## Reformatting the ephemeral disk

The SK Hynix can be reformatted on its own without touching the RAID0. It
holds `/`, so this cannot run on the live system: boot the ISO, get the
repo, then:

```sh
sudo nix --extra-experimental-features 'nix-command flakes' \
  run github:nix-community/disko/latest -- --mode destroy nixos/disko-ephemeral.nix
sudo nix --extra-experimental-features 'nix-command flakes' \
  run github:nix-community/disko/latest -- --mode format nixos/disko-ephemeral.nix
```

Reboot. Nothing else is needed: `/` would have been emptied at boot anyway,
and the new disk gets the same partition label. This also destroys any extra
subvolume on that disk, such as a snapshot target (see [todo.md](todo.md)).

Replacing the disk with a different one means changing its id in
`disko-ephemeral.nix` first, then running the same commands.

## Adapting to different hardware

What is tied to this machine, and where:

| What | Where | Change when |
| --- | --- | --- |
| Disk ids | `nixos/disko-config.nix` (twice: `device` and disk2's `extraArgs`), `nixos/disko-ephemeral.nix` | Any disk changes. Only matters when running disko. |
| Disk count and sizes | Both disko files | Not exactly two drives for the RAID0, or none for `/`. Dropping the RAID0 means removing the `extraArgs` device and the raid flags. |
| CPU vendor | `nixos/hardware-configuration.nix`: `kvm-amd`, `hardware.cpu.amd.updateMicrocode` | Intel: `kvm-intel` and `hardware.cpu.intel.updateMicrocode` |
| initrd drivers | `boot.initrd.availableKernelModules` in `hardware-configuration.nix` | New motherboard or storage controller. Regenerate with `nixos-generate-config --show-hardware-config --no-filesystems` and merge by hand; keep filesystems out, disko owns them. |
| NVIDIA | `nixos/nvidia.nix`, the `nvidia*` modules in `boot.initrd.kernelModules`, `services.xserver.videoDrivers`, `nixpkgs.config.cudaSupport` (all in `configuration.nix`), `nixos/cachix/cuda.nix` | A non-NVIDIA GPU: drop `nvidia.nix` from `imports`, the modules, the video driver, `cudaSupport` (which otherwise rebuilds a lot of packages with CUDA) and the CUDA cache file. For AMD, put `amdgpu` in `boot.initrd.kernelModules` for early KMS and `videoDrivers = [ "amdgpu" ]`. |
| Hostname | `networking.hostName` and `nixosConfigurations.XDDD` in `flake.nix` | Optional. Keep them equal so `--flake .` keeps working. |
| Audio ports | `nixos/audirvana.nix`, `nixos/rygel.nix` | Only if the network setup changes. |

After changes, check the config builds before touching the new machine:

```sh
nix build .#nixosConfigurations.XDDD.config.system.build.toplevel
```
