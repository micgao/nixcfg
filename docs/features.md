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

### nvidia-smi workaround

Since nixpkgs moved to patchelf 0.19, the driver's `bin/` tools
(`nvidia-smi`, `nvidia-powerd`, the MPS tools) segfault on start: patching
the interpreter and rpath in one patchelf call leaves a read-only segment
over `.dynamic` ([nixpkgs#576412](https://github.com/NixOS/nixpkgs/issues/576412),
[patchelf#674](https://github.com/NixOS/patchelf/issues/674)). The fix,
[nixpkgs#576397](https://github.com/NixOS/nixpkgs/pull/576397), splits the
call in two; it was merged to master on 2026-10-21.

Until it reaches `nixos-unstable`, `nvidia.nix` builds a separate
`nvidia-smi`: it takes the driver's unpatched copy (`origBin/nvidia-smi`),
re-applies the same rpath and interpreter in two patchelf calls, and puts it
in `systemPackages` with `hiPrio` so it shadows the broken one. The driver
package itself, and with it every GL/Vulkan library, is left untouched;
an earlier attempt that overrode the driver package itself was followed by
dota2 crashing inside `libnvidia-glcore` at Vulkan init.

Once the pinned nixpkgs contains the fix (detected by the comment it adds
to `nvidia-x11/builder.sh`), the workaround turns itself off and evaluation
prints a warning to delete it.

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

### Music Player Daemon

`nixos/mpd.nix` runs mpd as a user service, adapted from home-manager's
`services.mpd` (the NixOS `services.mpd` module is a system service, which
this config avoids). The config is generated in the store and passed on the
command line, so nothing is written to `~/.config`.

- Music in `~/Music`; database, state, stickers and playlists in
  `~/.local/state/mpd` (the unit's `StateDirectory`, created by systemd).
- Output to PipeWire, so it shares the DAC with desktop audio.
- Socket-activated: `mpd.socket` listens on `127.0.0.1:6600` from login, and
  the first client starts `mpd.service`. Not reachable from the network; the
  port is not in the firewall, and zeroconf publishing is off.

### UPnP renderer

`nixos/upmpdcli.nix` runs upmpdcli, a UPnP AV and OpenHome renderer that
hands playback to mpd, so Audirvāna can play to this machine. It appears
as "XDDD-UPnP/AV", a plain UPnP AV renderer, which is what Audirvāna
looks for. OpenHome is off (`openhome = 0`): only OpenHome apps (Kazoo,
BubbleUPnP, Lumin) use it, and it adds a playlist, radio and a
streaming-credentials service that aren't needed here.

UPnP has no authentication: while upmpdcli runs, anything on the network can
control playback and make mpd fetch any HTTP URL. To limit that, port 30802
(UPnP) and UDP 1900 (SSDP) are open only on Wi-Fi interfaces
(`networking.firewall.interfaces."wl+"`, an iptables wildcard; switching the
firewall to nftables needs the exact interface name instead), since the
Audirvāna remote on the phone always reaches it over Wi-Fi. Nothing here
does UPnP port mapping on the router (IGD).

It is started by hand like Audirvāna (`systemctl --user start upmpdcli`);
starting it pulls in `mpd.socket`. Its cache (`~/.cache/upmpdcli`) is where
upmpdcli puts it when not run as root.

It replaced Rygel (2026-10-21), whose bundled server plugins crashed and
which needed a hand-picked plugin directory.

upmpdcli and its two libraries are local packages (`upmpdcli`, `libupnpp`,
`libnpupnp`); nixpkgs has none of them. They are built from the release
tarballs. Upstream (lesbonscomptes.com, framagit.org/medoc92) was
unreachable or under construction when packaged, so each `fetchurl` tries
OpenWrt's source mirror first (upstream first made builds hang retrying)
and upstream second; the hashes match the ones OpenWrt and
Homebrew publish. The GitHub repo `triplem/upmpdcli` is the old autotools
tree and not used.

## Networking

iwd handles Wi-Fi and IP configuration itself (dhcpcd off, no
NetworkManager), with MAC randomization `once`. systemd-resolved for DNS.
Saved networks are not persisted, so Wi-Fi is reconnected after each reboot.
The firewall is on. The only openings are the audio ports above (upmpdcli's on Wi-Fi only) and mDNS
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

## Local LLMs

### Ollama

`nixos/ollama.nix`: the Ollama server as a user service, adapted from the
home-manager module rather than the NixOS `services.ollama`, which runs as
a system `DynamicUser` with models in `/var/lib/ollama` (wiped at reboot
here unless persisted). As a user service it runs as `micgao` with
Ollama's defaults, so models and keys live in `~/.ollama` on the stateful
`/home`.

- Package `pkgs.ollama-cuda`. With `cudaSupport = true` this is the same
  derivation as `pkgs.ollama`; naming it makes the CUDA build explicit. It
  comes from the CUDA binary cache.
- Listens on `127.0.0.1:11434` only (no firewall opening).
- `OLLAMA_CONTEXT_LENGTH = 65536`: the Hermes agent refuses contexts under
  64k tokens, and Ollama's default is lower. A larger context uses more
  VRAM per loaded model.
- Starts with the user session (`wantedBy = default.target`). Idle, it holds
  no VRAM; a model is unloaded 5 minutes after its last request
  (`OLLAMA_KEEP_ALIVE`).
- The `ollama` CLI is in `systemPackages` and talks to the service:
  `ollama pull <model>`, `ollama run <model>`, `ollama ps`. Logs:
  `journalctl --user -u ollama`.

## Nix

`nixos/nix.nix`: flakes on, channels off, store auto-optimised, XDG base
directories for Nix's own files, only root trusted. Binary caches are in
`nixos/cachix/` (see [structure.md](structure.md#binary-caches)).
