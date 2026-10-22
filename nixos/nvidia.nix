{
  config,
  lib,
  pkgs,
  ...
}:
let
  nvidia = config.hardware.nvidia.package;
  # see docs/features.md#nvidia-smi-workaround
  upstreamFixed = lib.hasInfix "Two separate patchelf invocations" (
    builtins.readFile "${pkgs.path}/pkgs/os-specific/linux/nvidia-x11/builder.sh"
  );
  nvidia-smi =
    pkgs.runCommand "nvidia-smi-${nvidia.version}" { nativeBuildInputs = [ pkgs.patchelf ]; }
      ''
        install -Dm755 ${nvidia.bin}/origBin/nvidia-smi $out/bin/nvidia-smi
        patchelf --set-rpath "$(patchelf --print-rpath ${nvidia.bin}/bin/nvidia-smi)" $out/bin/nvidia-smi
        patchelf --set-interpreter "$(patchelf --print-interpreter ${nvidia.bin}/bin/nvidia-smi)" $out/bin/nvidia-smi
      '';
in
{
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

  environment.systemPackages = lib.optional (!upstreamFixed) (lib.hiPrio nvidia-smi);
  warnings = lib.optional upstreamFixed "nixpkgs now has the nvidia-smi patchelf fix (nixpkgs#576397); remove the workaround from nixos/nvidia.nix.";
}
