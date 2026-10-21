{ config, lib, pkgs, ... }:
let
  nvidia = config.hardware.nvidia.package;
  # see docs/features.md#nvidia-smi-workaround
  upstreamFixed = lib.hasInfix "Two separate patchelf invocations"
    (builtins.readFile "${pkgs.path}/pkgs/os-specific/linux/nvidia-x11/builder.sh");
  nvidia-smi = pkgs.runCommand "nvidia-smi-${nvidia.version}" { nativeBuildInputs = [ pkgs.patchelf ]; } ''
    install -Dm755 ${nvidia.bin}/origBin/nvidia-smi $out/bin/nvidia-smi
    patchelf --set-rpath "$(patchelf --print-rpath ${nvidia.bin}/bin/nvidia-smi)" $out/bin/nvidia-smi
    patchelf --set-interpreter "$(patchelf --print-interpreter ${nvidia.bin}/bin/nvidia-smi)" $out/bin/nvidia-smi
  '';
in {
  hardware = {
    nvidia = {
      branch = "bleeding_edge";
      # package = config.boot.kernelPackages.nvidiaPackages.mkDriver {
      #   version = "615.78.08";
      #   sha256_64bit = "sha256-Pj9t3cLudnoIGFMAr3vjyyhuznZpjS3eNSRZl4LQf/4=";
      #   openSha256 = "sha256-HBINiOjL0ZJLIAJeNIBYHBnwgUXtNwPPtnFpAI1YwF4=";
      #   usePersistenced = false;
      #   useSettings = false;
      # };
      open = true;
      modesetting.enable = true;
      nvidiaSettings = false;
      videoAcceleration = true;
    };
  };

  environment.systemPackages = lib.optional (!upstreamFixed) (lib.hiPrio nvidia-smi);
  warnings = lib.optional upstreamFixed
    "nixpkgs now has the nvidia-smi patchelf fix (nixpkgs#576397); remove the workaround from nixos/nvidia.nix.";
}
