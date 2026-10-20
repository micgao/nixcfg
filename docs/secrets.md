# Secrets

Secrets are deployed with [sops-nix](https://github.com/Mic92/sops-nix).
They are committed encrypted in `secrets/secrets.yaml` and decrypted at boot
into `/run` (tmpfs), so nothing decrypted touches a disk. The module is
`nixos/secrets.nix`.

## Keys

Two age keys can decrypt every secret (listed in `.sops.yaml`):

| Key | Where | Used for |
| --- | --- | --- |
| machine | `/persist/var/lib/sops-nix/key.txt`, root `0600` | decrypting at boot |
| personal | off the machine (password manager or YubiKey), and in `~/.config/sops/age/keys.txt` while editing | editing secrets, recovery |

The personal key is what makes a reinstall or a lost `/persist` recoverable:
make a new machine key, add it to `.sops.yaml`, run `sops updatekeys`.

age keys rather than SSH or GPG: there is no openssh on XDDD (so no host key
to reuse), and GPG would need a keyring under `/persist` at boot. age
plugins (age-plugin-yubikey, age-plugin-tpm) can be added later through
`sops.age.plugins`.

`sops.age.generateKey` is not used: it is an activation script, and
`nixos-init` ignores those. The machine key is made by hand (below).

## How it fits the boot

- User password hashes (`neededForUsers = true`) are decrypted by
  `sops-install-secrets-for-users.service` into `/run/secrets-for-users`,
  ordered before `systemd-sysusers.service`, which `userborn.service`
  aliases. userborn then reads them through `hashedPasswordFile`.
- Other secrets go to `/run/secrets` after userborn, so they can be owned
  by any user.
- sops-nix picks these systemd units itself when userborn is enabled
  (`sops.useSystemdActivation`).
- `/persist` is `neededForBoot`, so the key is there before either unit
  runs. `/persist/var/lib/sops-nix` is a `persist` entry with
  `bind = false`: it is only created, not bind-mounted.
- If decryption fails, userborn fails to read the hash file and errors out
  for that boot. Test changes to the keys with `nixos-rebuild boot` and keep
  the previous generation to fall back to.

## Setup (once)

```sh
nix shell nixpkgs#age nixpkgs#sops nixpkgs#mkpasswd
# personal key: store keys.txt in the password manager too
mkdir -p ~/.config/sops/age && age-keygen -o ~/.config/sops/age/keys.txt
# machine key
sudo install -d -m 0700 /persist/var/lib/sops-nix
sudo sh -c 'umask 077; age-keygen -o /persist/var/lib/sops-nix/key.txt'
sudo age-keygen -y /persist/var/lib/sops-nix/key.txt   # prints its public key
```

Put both public keys in `.sops.yaml`, then create the secrets:

```sh
sops secrets/secrets.yaml
```

```yaml
passwords:
  root: <output of mkpasswd>
  micgao: <output of mkpasswd>
```

`mkpasswd` makes yescrypt hashes by default. The old hashes
stay in git history, so this is the moment to pick new passwords.
Commit `.sops.yaml` and `secrets/secrets.yaml`, then
`sudo nixos-rebuild boot --flake .` and reboot. Until `secrets.yaml`
exists the config does not evaluate.

## Day to day

```sh
sops secrets/secrets.yaml        # edit (needs the personal key)
sops updatekeys secrets/secrets.yaml   # after changing recipients in .sops.yaml
```

A new secret is a key in the YAML plus a `sops.secrets."<path>"` entry in
`nixos/secrets.nix`; its file is `config.sops.secrets."<path>".path`.
