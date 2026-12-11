# Installing

Day to day is `sudo nixos-rebuild switch --flake .` (or `boot` for anything in
the initrd: `persist` entries, `wipe-root`, kernel, NVIDIA). Roll back from the
systemd-boot menu (5 generations) or with `nixos-rebuild switch --rollback`.

## Fresh install on this hardware

This wipes all three disks, `/home` and `/persist` included. From the NixOS
unstable minimal ISO, booted in UEFI mode:

1. Get online (`iwctl`, then `station <interface> connect <SSID>`), and
   clone the repo: `nix-shell -p git`, `git clone https://github.com/micgao/nixcfg /tmp/nixcfg`.
   Run the following flake commands from `/tmp/nixcfg`.
2. Check the disk ids in both disko files against `ls -l /dev/disk/by-id/`.
3. Partition, format and mount at `/mnt`:
   ```sh
   sudo nix --extra-experimental-features 'nix-command flakes' \
     run github:nix-community/disko/latest -- --mode destroy,format,mount --flake .#XDDD
   ```
4. Install, then put the sops machine key in place, or nobody can log in
   ([secrets.md](secrets.md)):
   ```sh
   sudo nixos-install --flake .#XDDD --no-root-passwd
   sudo install -d -m 0700 /mnt/persist/sops-nix
   sudo install -m 0600 key.txt /mnt/persist/sops-nix/key.txt
   ```
5. Reboot, reconnect Wi-Fi, and clone the repo to
   `/srv/goodfellow/repos/nixcfg`: `audio/reaper.nix` links a file from that
   checkout.

## Moving the disks to a new machine

Nothing on the disks is tied to the machine: the mounts use GPT partition
labels (`/dev/disk/by-partlabel/disk-<disk>-<partition>`), by-id paths only
matter when disko runs, and btrfs finds its RAID0 members itself. Renaming a
disk or partition in a disko file changes the expected label, so the real
partition would need relabelling (`sgdisk -c`).

Make any hardware changes (below) and build them before moving. On the new
machine, boot disk1 (systemd-boot installs the `EFI/BOOT/BOOTX64.EFI`
fallback), then run `sudo nixos-rebuild boot --flake . --install-bootloader`
once to add a proper boot entry.

## Reformatting the ephemeral disk

The SK Hynix can be reformatted without touching the RAID0. It holds `/`, so
do it from the ISO:

```sh
disko() { sudo nix --extra-experimental-features 'nix-command flakes' run github:nix-community/disko/latest -- "$@"; }
disko --mode destroy nixos/storage/disko-ephemeral.nix
disko --mode format nixos/storage/disko-ephemeral.nix
```

For a replacement disk, change its id in `disko-ephemeral.nix` first. This also
destroys any extra subvolume on it, such as a future backup target.

Disk files are in `nixos/storage/`; detected hardware is in `nixos/hardware/`.

## Adapting to different hardware

| What | Where |
| --- | --- |
| Disk ids, count, sizes | Both disko files (disk1's id appears twice: `device` and disk2's `extraArgs`) |
| CPU vendor | `hardware-configuration.nix`: `kvm-amd`, `hardware.cpu.amd.updateMicrocode` |
| initrd drivers | `availableKernelModules` in `hardware-configuration.nix`; regenerate with `nixos-generate-config --show-hardware-config --no-filesystems` and merge by hand (disko owns filesystems) |
| GPU | `hardware/nvidia.nix`, `system/boot.nix` (initrd), `desktop/session.nix` (videoDrivers), `system/packages.nix` (CUDA), `system/cachix/cuda.nix`. For AMD: `amdgpu` in `boot.initrd.kernelModules` and `videoDrivers = [ "amdgpu" ]` |
| Hostname | `networking.hostName` and `nixosConfigurations.XDDD`; keep them equal so `--flake .` works |
