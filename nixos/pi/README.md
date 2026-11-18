# pi — install with nixos-anywhere

> **Status: not deployed. The Pi runs Debian 13 (trixie), not NixOS.**
> Three days of attempts in early November 2026 did not produce a box that boots NixOS, and it is
> configured by hand instead. `nixosConfigurations.pi` still evaluates and builds; it is the surviving
> half of that attempt, kept because the diagnosis — the LED codes, the firmware → U-Boot → extlinux
> chain, the one remaining dated difference (`FDTDIR`, `852a12d`), and what each afternoon's test
> eliminated — is the expensive half, and it lives in Puck's memory under `projects/pi-boot*.md`.
> **Read that before retrying any step below.** Nothing here has been run against the live box.

1. Boot the Pi from Pi OS, **on Ethernet** (the kexec installer has no Wi-Fi), with your key in root's or a sudo user's `authorized_keys`.
2. On the Pi: `ls -l /dev/disk/by-id/ | grep -i mmc`; put the whole-disk id into `device` in `disko.nix`.
3. Put your public key in `users.users.puck` in `configuration.nix`, or you're locked out after reboot.
4. From the desktop:

```sh
nix run github:nix-community/nixos-anywhere -- \
  --flake .#pi \
  --build-on remote \
  -i ~/.ssh/<KEY> \
  --target-host <USER>@<PI_IP>
```

`--build-on remote` builds the aarch64 closure on the Pi itself; drop it if the desktop has `boot.binfmt.emulatedSystems = [ "aarch64-linux" ]`.

**Why ext4:** on cheap SD flash, btrfs CoW and metadata duplication cost writes and gain nothing here (no snapshots, one disk).

**Why the firmware copy in `disko.nix`:** the Pi 4B has no UEFI. Its boot ROM reads `config.txt` from the first FAT partition, loads U-Boot, and U-Boot reads `extlinux/extlinux.conf` (written by `generic-extlinux-compatible`). An SD image would ship those firmware files; disko formats an empty FAT, so `postMountHook` copies them in. They are not updated by `nixos-rebuild`.
