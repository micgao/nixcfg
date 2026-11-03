# Secrets

[sops-nix](https://github.com/Mic92/sops-nix), configured in
`nixos/system/secrets.nix`. Secrets are committed encrypted in `secrets/secrets.yaml`
and decrypted at boot into `/run` (tmpfs).

## Keys

Two age keys can decrypt everything (`.sops.yaml`):

- machine: `/persist/sops-nix/key.txt`, root `0600`, used at boot;
- personal: kept off the machine (password manager), and in
  `~/.config/sops/age/keys.txt` while editing. It is what makes a lost
  `/persist` recoverable: make a new machine key, add it to `.sops.yaml`, run
  `sops updatekeys secrets/secrets.yaml`.

age rather than SSH or GPG: there is no openssh host key, and GPG would need a
keyring at boot. `sops.age.generateKey` is not used because it is an
activation script, which `nixos-init` ignores.

Password hashes (`neededForUsers`) are decrypted before userborn creates the
users. If decryption fails, nobody can log in for that boot, so test key
changes with `nixos-rebuild boot` and keep the previous generation.

## Making keys

```sh
nix shell nixpkgs#age nixpkgs#sops nixpkgs#mkpasswd
mkdir -p ~/.config/sops/age && age-keygen -o ~/.config/sops/age/keys.txt   # personal
sudo install -d -m 0700 /persist/sops-nix
sudo sh -c 'umask 077; age-keygen -o /persist/sops-nix/key.txt'            # machine
sudo age-keygen -y /persist/sops-nix/key.txt                               # its public key
```

Put both public keys in `.sops.yaml`. Password hashes come from `mkpasswd`.

## Day to day

```sh
sops secrets/secrets.yaml                # edit (needs the personal key)
sops updatekeys secrets/secrets.yaml     # after changing recipients
```

A new secret is a key in the YAML plus `sops.secrets."<path>"` in
`nixos/system/secrets.nix`; its file is `config.sops.secrets."<path>".path`.
