{ inputs, config, ... }:
{
  nixpkgs = {
    config = {
      allowUnfree = true;
      cudaSupport = true;
    };
    overlays = [
      inputs.self.overlays.default
    ];
  };
}
