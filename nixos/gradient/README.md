# gradient

Self-hosted Gradient CI server and worker for this repository, running as a
Proxmox VM on bogg (VM 130, 10.37.1.30). Replaces the public Gradient
instance, whose ephemeral GitHub Actions workers fail evaluation on the
npm-fetch packages.

Teardown: delete this directory, the `gradient` output and the `gradient`
input in `flake.nix`, then destroy VM 130.
