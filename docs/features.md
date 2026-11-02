# Features

Only the parts whose reasons aren't visible in the code. Everything else is
plain NixOS options in `nixos/configuration.nix`.

## NVIDIA

`nixos/nvidia.nix`: open kernel module from the `bleeding_edge` branch,
loaded in the initrd for early KMS. `nixpkgs.config.cudaSupport = true`
builds packages with CUDA where they support it; `nixos/cachix/cuda.nix`
covers most of them.

### nvidia-smi workaround

Since nixpkgs moved to patchelf 0.19, the driver's `bin/` tools segfault:
patching interpreter and rpath in one call leaves a read-only segment over
`.dynamic` ([nixpkgs#576412](https://github.com/NixOS/nixpkgs/issues/576412)).
The fix, [nixpkgs#576397](https://github.com/NixOS/nixpkgs/pull/576397),
splits the call in two.

Until it reaches `nixos-unstable`, `nvidia.nix` re-patches only `nvidia-smi`
from the driver's unpatched `origBin/` copy, in two calls, and shadows the
broken one with `hiPrio`. The driver package itself is left alone: overriding
it made dota2 crash in `libnvidia-glcore` at Vulkan init. Once nixpkgs has the
fix (detected from `nvidia-x11/builder.sh`), the workaround switches off and
evaluation warns to delete it.

## Audio

PipeWire allows rates from 44.1 to 768 kHz so the DAC follows the source.
The audio daemons below are user services rather than the NixOS system
services, so their state lives in `/home` and nothing needs persisting. They
are started by hand (`systemctl --user start <name>`).

- `audirvana.nix`: Audirvāna Studio (local package). A security wrapper gives
  it `cap_sys_nice`; its remote and UPnP ports (30800, 30801) are pinned via a
  generated `adminconfig.json` and opened in the firewall. Avahi publishes it.

### Music Player Daemon

`nixos/mpd.nix`, adapted from home-manager's `services.mpd`. The config is in
the store and passed on the command line. Music is in `~/.media/music`, state
in `~/.local/state/mpd` (the unit's `StateDirectory`). mpd 0.24 does not
expand `$XDG_STATE_HOME`, so that path is written out. Output goes to
PipeWire. `mpd.socket` listens on `127.0.0.1:6600` from login and starts the
service on first connect; it is not reachable from the network.

### UPnP renderer

`nixos/upmpdcli.nix`: upmpdcli hands UPnP AV playback to mpd, so Audirvāna
can play to this machine ("XDDD-UPnP/AV"). OpenHome is off; only OpenHome
apps use it. It replaced Rygel, whose plugins crashed.

UPnP has no authentication: while it runs, anything on the network can control
playback and make mpd fetch any URL. So its ports (TCP 30802, UDP 1900) are
open only on Wi-Fi interfaces (`firewall.interfaces."wl+"`, an iptables
wildcard; nftables would need `wl*` or the exact name), which is where the
phone remote is.

upmpdcli, `libupnpp` and `libnpupnp` are local packages; nixpkgs has none of
them. Upstream's server often hangs, so each `fetchurl` tries OpenWrt's mirror
first.

## Hermes Agent

[Hermes Agent](https://github.com/NousResearch/hermes-agent) as user services
for `micgao`, state in `~/.hermes`. Upstream's NixOS module runs a system
service as a `hermes` user in `/var/lib` (would need persisting and can't share
state with a desktop session); its Home Manager module has the right shape,
but there is no Home Manager here. So `nixos/modules/hermes-agent.nix` ports
the Home Manager module: same `services.hermes-agent` options, reusing
upstream's `nix/moduleCommon.nix`. Differences:

- state is written by `hermes-agent-setup.service`, a oneshot the other
  units `Require`, instead of `home.activation`;
- units carry `ConditionUser=micgao` so the greeter's user manager skips them.

Units (started by hand; `autoStart = true` adds them to `default.target`):
`hermes-agent` (`hermes gateway`, messaging and cron) and `hermes-backend`
(`hermes dashboard` on `127.0.0.1:9119`). Both want `ollama.service`.

Hermes Desktop (`desktop.enable`) gets `HERMES_HOME` baked into its wrapper,
since launchers read no shell profile. With `generateSessionToken`, the setup
unit writes `~/.hermes/dashboard-token` once and the app attaches to the
running `hermes-backend` with it.

A rebuild doesn't restart user units: `systemctl --user restart hermes-agent
hermes-backend` after changing settings. The CLI is in managed mode, so
`hermes setup` and `hermes config set` refuse; change settings in Nix.
`settings` is merged into `~/.hermes/config.yaml` at each start.

Secrets (API keys, bot tokens) go in sops as one dotenv blob, never in
`settings` or `environment`, which land in the store:

```nix
sops.secrets."hermes/env".owner = "micgao";                                    # secrets.nix
services.hermes-agent.environmentFiles = [ config.sops.secrets."hermes/env".path ]; # hermes-agent.nix
```

Messaging platforms also need `extraDependencyGroups = [ "messaging" ];`.

Hermes takes its version from the `install-stamp.json` baked into the
package (CLI and Desktop alike), and plugins check `requires_hermes` against
it. A source install reads it from git tags; upstream's flake has no git and
leaves it at `0.0.0`, which fails every minimum. `nixos/hermes-agent.nix`
overrides the package with the nearest stable release and the commit
distance from `hermes-agent-version.json`. Evaluation warns when that file
was written for a different rev than the lock.

Updating: `nix flake update hermes-agent && nixos/hermes-agent-version.sh`.
There is no cache; it builds locally (~700 MB). If an update breaks
evaluation, compare the module with upstream's `nix/homeManagerModules.nix`.

## Letta

`nixos/letta.nix` runs `letta server` from the Letta Code CLI
(`pkgs.letta-code`, see [model catalog](#model-catalog)) as a user service: the listener
that connects this computer to the Letta account, so agents and schedules can
run here. Upstream's flake has a NixOS module, but it is a system service with
its own state; as a user unit it shares `~/.letta` and the login with the
interactive CLI. Sign in once with `letta` before relying on the unit; until
then it fails and retries every 10 seconds.

It is in `default.target`, so it starts at login and stops with the user
manager when the last session ends. `Restart=always` brings it back after any
exit except `systemctl --user stop letta-server`. `ConditionUser` keeps the
greeter's user manager from starting it. The agent runs shell tools, so
`PATH` is the login one (wrappers, per-user profile, system profile) rather
than the bare unit default. A rebuild doesn't restart it: `systemctl --user
restart letta-server` after updating `llm-agents`.

Letta's sandbox probe runs `bwrap ... /bin/true` and reports any failure as
"user namespaces are unavailable". NixOS has no `/bin/true`, so the probe
failed and the memory subagent ran unsandboxed. A tmpfiles rule links it to
coreutils at boot; drop it once Letta probes with a `PATH` lookup. `bubblewrap` is
added to the unit's `PATH` only, so the interactive CLI runs without the
sandbox unless `bwrap` is installed elsewhere.

### Model catalog

With the local backend, Letta Code takes its model list (the `/model` picker,
`letta model list`) from pi-ai's per-provider catalogs, which bun inlines into
the single-file `letta.js` at build time. Anthropic and OpenRouter have no
live model refresh, so a model missing from that data can't be picked, and
`letta model set` rejects it too: an unknown handle falls through to the same
list and fails with "Model is not available on this backend". No relogin or
cache purge helps.

Letta Code pins an old pi-ai (0.99.x) that predates Claude Haiku 5.5, and
upstream hasn't bumped it. So `pkgs/by-name/letta-code` wraps the `llm-agents`
package and, in `postFixup`, splices the entries from
`catalog-additions.json` into the bundled catalogs before they are flattened.
The entries are copied verbatim from a newer pi-ai's `providers/data/*.json`
(same schema), each placed after the key it follows there. The overlay passes
`inputs` to local packages for this.

`patch-catalog.mjs` fails the build if an anchor key is gone or an added
model is already in the bundle. That means Letta Code bumped pi-ai: drop the
entries it now ships (or the whole package, wiring `letta.nix` back to the
`llm-agents` one).

### Core memory dollar patterns

The local backend builds the system prompt with
`prompt.replaceAll("{CORE_MEMORY}", coreMemory)`. With a string replacement,
JavaScript treats `` $` ``, `$'`, `$&` and `$$` in the memory text as
patterns: `` $` `` pastes everything before the placeholder (the whole base
prompt) into the middle of the agent's memory. A shell lesson in Puck's
persona did exactly that on 2026-10-30. `patch-core-memory.mjs` changes the
call to the function form, `() => coreMemory`, which inserts the text
literally. It fails the build if the line is gone or already fixed upstream;
then drop it. Restart `letta-server` after switching.

## T3 Code

`pkgs.t3code` (`pkgs/by-name/t3code`) wraps the `llm-agents` package so the
background service works without a `node` on any `PATH`. Upstream's CLI is
fine as packaged; the service is not. `t3 service install` writes a unit
whose `ExecStart` is `~/.t3/runtime/versions/<version>/t3`, never the `t3`
that ran the install, and fills that directory by downloading upstream's
generic-Linux release: a single executable with Node embedded, linked
against `/lib64/ld-linux-x86-64.so.2`. NixOS has no such loader, so the
unit dies on exec. The launcher then starts each server version from the same
tree (`versions/<v>/t3 serve`).

The installer skips the download when the version directory already has a
`t3` and an `.install-complete` naming that version. So the wrapper points
`versions/<version>` at a directory in its own output holding exactly that,
with `t3` linking back to the wrapper and from there to the store `node`.
It does this on every run, before handing off, replacing whatever is there
(an earlier download, a half-finished one). Upstream's pruner leaves symlinks
alone. The wrapper's own commands use store paths, since a unit's `PATH` has
no coreutils guarantee either.

The link is not a GC root. After bumping `llm-agents`, run any `t3` command
once and then `t3 service install` again so the unit names the new version;
the old link dangles once the previous output is collected. Don't use
`t3 update`: it downloads the generic binary again.

## Ollama

`nixos/ollama.nix`: the server as a user service (adapted from home-manager)
rather than the NixOS `services.ollama`, which uses a `DynamicUser` with
models in `/var/lib/ollama`, wiped here at boot. As `micgao`, models live in
`~/.ollama`. `pkgs.ollama-cuda` is the same derivation as `pkgs.ollama` with
`cudaSupport`; naming it just makes that explicit. Listens on
`127.0.0.1:11434` only.

To use it from Hermes, set the `model` block in `hermes-agent.nix` (base URL
`http://127.0.0.1:11434/v1`) and `OLLAMA_CONTEXT_LENGTH = "65536"` in
`ollama.nix`: Hermes refuses contexts under 64k and Ollama defaults lower.
Both are commented out at the moment.

## Memory

`nixos/memory.nix`: zram swap plus earlyoom.

The desktop has frozen hard 5-6 times during big builds, usually right after a
full GC (so most of the closure is substituted again), taking Wi-Fi down
until a BIOS reset. A repro on 2026-11-01 (`nix build --store
~/nix-repro-store` of the running system into an empty store; logs in
`~/crashlog/`) showed the `nix` process growing steadily while only
substituting, to 7.3 GB RSS after ~4,600 paths and ~10 minutes, 1.5 GB in the
last 30 s. RAM available fell from 10.6 to 4.2 GB with swap filling. It was
stopped before the freeze; temperatures and Wi-Fi were normal throughout. In
a normal build the daemon does the substituting, so the growth would be in
`nix-daemon`. Cause in Nix not found yet; see [todo.md](todo.md).

The kernel OOM killer acts only when memory is fully exhausted, so with zram
the system thrashes and freezes first. systemd-oomd is enabled by default in
NixOS but watches no cgroups (`enableRootSlice`, `enableSystemSlice` and
`enableUserSlices` are all off), so it never kills anything. earlyoom acts on
low free RAM *and* swap and prefers killing Nix over the desktop.
