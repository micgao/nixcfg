# Features

What the system does, by area. Everything is in `nixos/configuration.nix`
unless another file is named.

## Boot and kernel

- systemd-boot on the ESP, 5 generations kept, `consoleMode = "auto"`.
- systemd in the initrd (`boot.initrd.systemd.enable`), required by the
  ephemeral root and `persist` (see [storage.md](storage.md)).
- `system.nixos-init.enable` and a mutable `/etc` overlay
  (`system.etc.overlay`) instead of the classic activation scripts.
- `linuxPackages_latest`. NVIDIA modules load in the initrd for early KMS.
- `scx-loader` (sched_ext schedulers, `Auto` mode) and `tuned` with
  power-profiles-daemon support, defaulting to `latency-performance`.
- zram swap, no disk swap.
- Console colours set to match the desktop theme.

## Graphics

`nixos/nvidia.nix`: the open NVIDIA kernel module from the `bleeding_edge`
branch, modesetting on, VA-API (`videoAcceleration`), no nvidia-settings.
32-bit graphics for Steam. `nixpkgs.config.cudaSupport = true` builds
packages with CUDA where they support it; the CUDA binary cache covers most
of them.

## Desktop

- Hyprland from its own flake, with its portal.
- greetd with tuigreet as the login screen.
- Portals: hyprland and gtk (plus the base `xdg-desktop-portal`), with the
  file chooser handled by `xdg-desktop-portal-termfilechooser` (a terminal
  file picker) and secrets by `oo7-portal`.
- dunst for notifications, `hyprpolkitagent` as a user service
  (`nixos/polkitagent.nix`).
- Fonts: Inter (sans), Besley (serif), Iosevka SS04 (mono, default),
  Ioskeley Mono, Noto Emoji, Nerd Font symbols, Material Symbols. Default font packages are off;
  hinting medium, RGB subpixel.
- Keyboard layouts `us` and `ca`.

## Audio

PipeWire with ALSA, Pulse and JACK, tuned for high-resolution playback:
48 kHz default, rates allowed from 44.1 kHz up to 768 kHz so the DAC follows
the source, quantum 1024 (512 to 8192).

- `nixos/audirvana.nix`: Audirvāna Studio (local package) as a user service,
  started by hand (`wantedBy` is commented out). A security wrapper gives it
  `cap_sys_nice`. Its remote and UPnP ports (30800, 30801) are fixed through
  a generated `adminconfig.json` and opened in the firewall. Avahi publishes
  it on the network.
- `nixos/rygel.nix`: a Rygel UPnP renderer (port 30802, SSDP on UDP 1900) so
  Audirvāna can play to this machine through PipeWire, keeping the DAC shared
  with desktop audio. Only the Playbin plugin is loaded, because Rygel's
  bundled example server plugins crash at startup. Also started by hand.

## Networking

iwd handles Wi-Fi and IP configuration itself (dhcpcd off, no
NetworkManager), with MAC randomization `once`. systemd-resolved for DNS.
Saved networks are not persisted, so Wi-Fi is reconnected after each reboot.
The firewall is on. The only openings are the audio ports above and mDNS
(UDP 5353, from `services.avahi.openFirewall` in `audirvana.nix`).
Bluetooth is not enabled.

## Security and identity

- sudo-rs instead of sudo, and run0; both need the wheel password.
- Users are fully declarative (`mutableUsers = false`, password hashes from
  sops-nix, see [secrets.md](secrets.md)), created by userborn with its state in `/etc/userborn` (persisted).
- oo7 as the secret service, unlocked at login through PAM (greetd, login).
- SSH agent and GnuPG agent.

## Shell and tools

zsh is the login shell, nushell installed. Neovim nightly is the default
editor (`vi` alias), `ov` the pager. nix-index-database with `comma` runs
programs that aren't installed (`, <program>`). direnv with nix-direnv
loads per-project dev shells (`programs.direnv`). Firefox Nightly and Helium
(Wayland flags set) as browsers. Terminals: wezterm, ghostty and kitty in
`users.users.micgao.packages`, foot through `programs.foot`. Other user
packages and CLI tools are in `users.users.micgao.packages`.

## Virtualisation and gaming

- libvirtd with QEMU/KVM and swtpm, plus virt-manager. Guests are not
  autostarted (`onBoot = "ignore"`).
  System VMs live in `/var/lib/libvirt` and are wiped at reboot; user-session
  VMs in `~/.local/share/libvirt` persist.
- `nixos/gaming.nix`: Steam with gamescope and MangoHud, gamescope with WSI
  and `cap_sys_nice`.

## Nix

`nixos/nix.nix`: flakes on, channels off, store auto-optimised, XDG base
directories for Nix's own files, only root trusted. Binary caches are in
`nixos/cachix/` (see [structure.md](structure.md#binary-caches)).
