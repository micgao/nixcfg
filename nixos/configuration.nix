{ inputs, ... }:
{
  imports = [
    ./system/base.nix
    ./system/boot.nix
    ./system/users.nix
    ./system/goodfellow.nix
    ./system/programs.nix
    ./system/packages.nix
    ./system/nix.nix
    ./system/cachix.nix
    ./system/secrets.nix
    ./system/tailscale.nix

    ./hardware/hardware-configuration.nix
    ./hardware/devices.nix
    ./hardware/nvidia.nix
    ./hardware/gpu-wedge-capture.nix
    ./hardware/memory.nix

    ./storage/disko-config.nix
    ./storage/disko-ephemeral.nix
    ./storage/ephemeral-root.nix
    ./storage/backup.nix
    ./storage/trim.nix

    ./desktop/session.nix
    ./desktop/virtualisation.nix
    ./desktop/gaming.nix
    ./desktop/polkitagent.nix
    ./desktop/clip-persist.nix
    ./desktop/rex.nix

    ./audio/pipewire.nix
    ./audio/audirvana.nix
    ./audio/mpd.nix
    ./audio/upmpdcli.nix
    ./audio/reaper.nix

    ./ai/letta-household.nix
    ./ai/slork-door.nix
    ./ai/household-backend-sync.nix
    ./ai/puck-jobs.nix
    ./ai/porch-client.nix
    ./ai/puck.nix
    ./ai/ollama.nix
    ./ai/open-webui.nix

    # Manual-only: qmd-history-refresh bin (no timer — the 30-min indexing
    # service is the GPU-wedge suspect, convicted 2026-12-02)
    ./search/letta-history-index.nix

    inputs.disko.nixosModules.disko
    inputs.sops-nix.nixosModules.sops
    inputs.nix-index-database.nixosModules.default
    inputs.helium.nixosModules.default
    inputs.rex.nixosModules.default
  ];
}
