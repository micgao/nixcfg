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

## Hermes Agent

[Hermes Agent](https://github.com/NousResearch/hermes-agent) runs as two
user services for `micgao`, with its state in `~/.hermes` (in `/home`, so
nothing to persist). `nixos/hermes-agent.nix` holds the settings;
`nixos/modules/hermes-agent.nix` is the module.

Upstream offers four routes: `nix run`/`nix profile` (just the CLI, no
service), a Home Manager module (user service), a NixOS module (system
service as a `hermes` user in `/var/lib/hermes`, hardened) and the same
NixOS module in container mode (Docker, so the agent can `apt install`).
The NixOS routes are system services with state in `/var/lib`, which here
would need `persist` entries and a separate user; container mode also needs
Docker. The Home Manager module is the right shape, but this repo has no
Home Manager. So the local module is a port of it: it declares the same
`services.hermes-agent` options (upstream examples work unchanged) and
reuses upstream's shared code, `nix/moduleCommon.nix` from the
`hermes-agent` input, for the options, `config.yaml`, `.env`, documents and
plugins. What changes:

| Home Manager | Here |
| --- | --- |
| `home.activation` writes the state | `hermes-agent-setup.service`, a oneshot user unit that the others `Require`, so it runs on every (re)start |
| `systemd.user.services` in `~/.config` | NixOS `systemd.user.services`, with `ConditionUser=micgao` so other users' managers (greeter) skip them |
| `programs.hermes-agent` | the CLI goes into `users.users.micgao.packages`; `HERMES_HOME` is not exported because the CLI defaults to `~/.hermes` too |

Units, started by hand like the audio services (`autoStart = true` adds
`wantedBy = default.target`):

- `hermes-agent`: `hermes gateway`, the messaging gateway and cron
  scheduler. Cron jobs run as `systemd-run --user --scope`, so they stop
  with the user manager at logout (no linger).
- `hermes-backend`: `hermes dashboard` on `127.0.0.1:9119`, the web UI and
  the backend Hermes Desktop connects to.

Hermes Desktop (`desktop.enable`, Electron, in the app launcher as Hermes)
is the Home Manager module's `programs.hermes-agent.desktop`, ported the
same way: its wrapper carries `HERMES_HOME` and `HERMES_MANAGED`, because a
launcher reads no shell profile. Upstream's NixOS module has no desktop
option since its state belongs to the `hermes` system user, which a desktop
session can't share; here the app, CLI and services are all `micgao`.
`generateSessionToken` makes the setup unit write a random token to
`~/.hermes/dashboard-token` once; the backend reads it at start and the app
presents it, so the app attaches to the running `hermes-backend` and shares
its sessions. The launcher starts `hermes-backend` (and so the setup unit)
first; if the token is still unreadable it starts a backend of its own.

```sh
systemctl --user start hermes-agent hermes-backend
systemctl --user restart hermes-agent   # after a rebuild that changed settings
```

A rebuild does not restart user units, so restart them to pick up new
settings. `settings` is merged into `~/.hermes/config.yaml` at each start;
keys Nix does not set survive. `HERMES_MANAGED` and `~/.hermes/.managed` put
the CLI in managed mode: `hermes setup` and `hermes config set` refuse, so
change settings here.

The model is local Ollama through its OpenAI API
(`http://127.0.0.1:11434/v1`), so no API key is needed. Hermes refuses
contexts under 64k tokens and Ollama defaults lower, so Ollama needs
`OLLAMA_CONTEXT_LENGTH=65536` (or a Modelfile with `num_ctx`). Both Hermes
units `Want` and order after the `ollama` user service, which starts it with
them. The model is pulled once by hand: `ollama pull qwen3-coder:30b`.

### API keys

For a hosted provider or a messaging platform, put the keys in sops as one
dotenv blob and point `environmentFiles` at it. Merged into `~/.hermes/.env`
(mode 0600) at each start; never use `environment` or `settings` for secrets,
those land in the store.

```yaml
# sops secrets/secrets.yaml
hermes:
  env: |
    OPENROUTER_API_KEY=...
    TELEGRAM_BOT_TOKEN=...
```

```nix
# nixos/secrets.nix
sops.secrets."hermes/env".owner = "micgao";
# nixos/hermes-agent.nix
services.hermes-agent.environmentFiles = [ config.sops.secrets."hermes/env".path ];
```

Messaging platforms also need their dependency group:
`extraDependencyGroups = [ "messaging" ];` (rebuilds the package).

### Updating

`nix flake update hermes-agent`. There is no binary cache, so the package
(about 700 MB, Python env plus TUI and web UI) builds locally. The module
imports upstream's internal `nix/moduleCommon.nix`; if an update breaks
evaluation, compare with upstream's `nix/homeManagerModules.nix`.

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
