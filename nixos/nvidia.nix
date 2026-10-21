{ config, pkgs, ... }: {
  hardware = {
    nvidia = {
      branch = "bleeding_edge";
      # package = config.boot.kernelPackages.nvidiaPackages.bleeding_edge.overrideAttrs (old: {
      #   builder = pkgs.runCommand "nvidia-builder.sh" { } ''
      #     substitute ${old.builder} $out --replace-fail \
      #       'patchelf --interpreter "$(cat $NIX_CC/nix-support/dynamic-linker)" \' \
      #       '${
      #         pkgs.patchelf.overrideAttrs {
      #           version = "0.16.1";
      #           src = pkgs.fetchurl {
      #             url = "https://github.com/NixOS/patchelf/releases/download/0.16.1/patchelf-0.16.1.tar.bz2";
      #             hash = "sha256-q5FfP0zMRj2Wzh5yaFsWMRD5RcIq7lvGIRjVet/wq30=";
      #           };
      #           doCheck = false;
      #         }
      #       }/bin/patchelf --interpreter "$(cat $NIX_CC/nix-support/dynamic-linker)" \'
      #   '';
      # });
      open = true;
      modesetting.enable = true;
      nvidiaSettings = false;
      videoAcceleration = true;
    };
  };
}
