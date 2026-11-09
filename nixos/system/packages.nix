{ inputs, config, ... }:
{
  nixpkgs = {
    config = {
      allowUnfree = true;
      cudaSupport = true;
    };
    overlays = [
      inputs.self.overlays.default
      # Pinned, see docs/backups.md#pinned-rustic
      (final: prev: {
        inherit (inputs.nixpkgs-rustic.legacyPackages.${final.stdenv.hostPlatform.system}) rustic;
      })
    ];
  };
}
