# vps-beauharnois

An OVH VPS bought 2026-11-23 as the succession trial's second platform,
running NixOS from this flake. The trial's candidate App Servers are
retired. The box is paid until
2026-12-23 and then cancelled; until then it runs `vps-pulse` (a health
snapshot every 15 minutes) and the farewell burn (ArchiveTeam Warrior and
an unattached BOINC client).

## Boot

The box boots legacy BIOS (`/sys/firmware/efi` is absent), so it uses grub
on a BIOS-boot partition rather than systemd-boot; see `disko.nix`. The
root is mounted by `/dev/sda2` because the by-label device hung the first
boot.

## After cancellation

Delete this directory and the `vps-beauharnois` output in `flake.nix`, and
then the `vps-pulse` package, which nothing else uses.
