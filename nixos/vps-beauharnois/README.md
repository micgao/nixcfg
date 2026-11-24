# vps-beauharnois — install with nixos-anywhere

> **Status: DRAFT — nothing installed. The box currently runs Debian 13
> (trixie), as OVH provisioned it.** Bought 2026-11-23 for the succession
> trial's second platform (the room debate lives in the succession repo's
> `thread.md`; the apparatus is platform-neutral by design).

## Why this box exists

The trial's first platform is Fly (four candidate apps in Toronto); staging is
blocked by an undocumented exec budget, so Michael bought this box as the
second platform and the fallback lane. OVH candidates compare only against
OVH candidates; Fly candidates only against Fly candidates. The design
(pack contract, heartbeat block, records, privacy boundary) is platform-neutral;
only staging/transport differ.

## Why NixOS should install here where the Pi did not

The Pi's nixos-anywhere attempt failed because **PiOS ships no kexec** — the
tool boots its installer into the target's memory via kexec, and without it
there is no door. Debian 13 carries `kexec-tools` by default, so this box has
the door the Pi never did. The flake, disko layout and procedure below are
unchanged from the Pi attempt's surviving half.

## Procedure (not yet run — run in this order)

1. On the VPS, as root: `lsblk -f` — put the whole-disk device (`/dev/sda` or
   `/dev/vda`) into `device` in `disko.nix`; `ip -o link` — put the interface
   into `networking.interfaces` in `configuration.nix`.
2. Fill the EDIT ME key fields in `configuration.nix` (root + admin + puck).
   **No key, no post-reboot login.**
3. From the desktop:

```sh
nix run github:numtide/nixos-anywhere -- --flake .#vps-beauharnois root@vps-434e4e57.vps.ovh.ca
```

4. If the box does not come back: the OVH panel reinstalls Debian in a few
   clicks, and the failure diagnosis goes in the record (the Pi's three days
   are the expensive half of the house's knowledge; this box's attempts join
   that record honestly, whatever they show).

## What runs on the box

- Four candidate App Servers (`succession-m3`, `succession-m31`, `succession-spark`,
  `succession-neon`) on loopback ports 4501–4504, per-candidate state under
  `/var/lib/succession/<id>`, tokens from `/etc/succession/<id>.env`
  (Michael's hand, mode 600, never the repo).
- The heartbeat driver, loopback-only, Phase B. Its unit is disabled until wired to `apparatus/driver.mjs`.
- Nothing candidate-facing is reachable from outside; SSH is the only open port.
