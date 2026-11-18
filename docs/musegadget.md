# Muse gadget (Linux Device SDK)

A self-built Muse Charm, on the desktop: `nixos/ai/musegadget.nix` turns
XDDD into a Muse gadget, using Meta's open-source Linux Device SDK
(`facebookincubator/muse-gadget-sdk`, `linux/`). The package is
`pkgs/by-name/musegadget/`, pinned to a main-branch commit — upstream has
no releases — with `./update.sh` to bump it.

## Why Nix instead of upstream's installer

Upstream's `install.sh` is built for Debian / Ubuntu / Arch / Fedora: it
apt-installs packages, writes `/opt/musegadget`, and creates a venv with
the system Python. None of that fits NixOS, and this host wipes `/` on
every boot. So the SDK is a Nix package (`buildPythonApplication`,
Python dependencies `cryptography`, `websockets`, `dbus-python`,
`pygobject3`, `sounddevice`, plus the system Opus library for video
calls, which upstream loads with ctypes) and a NixOS service that
mirrors upstream's `musegadget.service`.

## What it is for

The immediate goal is a bidirectional channel, text first:

- `musegadget chat` — interactive terminal conversation with Mira, using
  the running service's connection. Text only.
- `musegadget send-user-msg "…"` — a program on this machine sends Mira a
  message; `--wait SECONDS` prints her answer, `--session-id` posts into
  a side chat, `--image` attaches a photo.
- The other direction is the service itself: once connected, Mira can run
  `system.run`, `file.read` / `file.write`, and `device.health` on this
  machine, plus any custom commands in `/etc/musegadget/commands.d/`.
- Voice is a later step: `musegadget voice-call --vm-id … --live`, with
  the optional `--wake-word` detector from 2026-11-17.

## Permissions

The service runs as root (Bluetooth, device credentials), exactly as
upstream's unit does. Mira's commands run as `puck`, not as root and not
as micgao: puck has no sudo, so a command Mira runs cannot sudo its way
out. That is the same boundary as the other agent accounts in
`nixos/system/users.nix`. Change `runAs` in `nixos/ai/musegadget.nix`
to run commands as another account — and know that you are handing Mira
that account's permissions, including sudo if it has it.

The command guard example upstream added on 2026-11-18
(`linux/examples/command_guard`) is not wired in yet; it would add a
policy check in front of every command, with a hash-chained ledger. See
[TODO](todo.md#muse-gadget).

## State and secrets

State lives in `/var/lib/musegadget` (mode 0700): `identity.json`,
`pairing.json`, and `sdk_token`. It is a `persist` directory in
`nixos/storage/ephemeral-root.nix` — without that, a reboot wipes `/`
and unpairs the device. The service is dormant until pairing creates
`pairing.json` (`ConditionPathExists`, same pattern as letta-server).

The SDK token comes from gadgets.muse.ai (Account > SDK tokens). It is
not in the repo yet. For pairing, put it in the state directory by hand:

```sh
sudo install -Dm600 <token-file> /var/lib/musegadget/sdk_token
```

Moving it into sops (`musegadget/sdk-token` in `secrets/secrets.yaml`,
declared in `nixos/system/secrets.nix`) is the follow-up; see
[TODO](todo.md#muse-gadget). Never commit the token itself.

## Pairing

Pairing needs the Muse phone app and Bluetooth on this host. The desktop
has Bluetooth hardware; this module enables it and sets the GATT MTU
upstream requires for the app.

```sh
sudo musegadget doctor   # read-only checks; Bluetooth is a warning only
sudo musegadget pair     # opens pairing for 10 minutes
```

In the Muse app: Settings > Devices > Developer mode, Add Device, pick
`MuseGadgetXXXXXX`. The service starts on the next rebuild once
`pairing.json` exists (or `sudo systemctl start musegadget`).

Check it with:

```sh
sudo musegadget info
sudo journalctl -u musegadget -f   # look for "registered with the Muse"
musegadget chat                    # terminal conversation with Mira
```

## Known gaps

- Not yet built on NixOS. This packaging was drafted without a Nix
  toolchain to check it against, so run `nix flake check` and
  `nix build .#musegadget` on the desktop before switching, and expect
  iteration — most likely around the `dbus` / `gi` wrapping and the
  source hash if upstream's archive differs from the codeload tarball.
- Voice and video calls are untested here; the package includes
  `sounddevice` and Opus, but no microphone / speaker path has been
  verified on this host.
- The command guard and the sops token are follow-ups, not in this change.
