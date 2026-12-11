{ config, ... }:
{
  hardware = {
    nvidia = {
      # Trial against the RTX 5060 Xid 62 crashes: the Vulkan beta driver
      # from nixpkgs PR 597965. nixpkgs still packages vulkan_beta at
      # 595.44.16, so 621.73.03 is pinned via mkDriver until the PR lands.
      branch = "vulkan_beta";
      package = config.boot.kernelPackages.nvidiaPackages.mkDriver {
        version = "621.73.03";
        persistencedVersion = "620.85.02";
        settingsVersion = "620.85.02";
        sha256_64bit = "sha256-6BMOyidgtlMPh8lIjHpR2RcEmDPtK8eeHEe6pcsgkC8=";
        sha256_aarch64 = "sha256-UyEPKATQxQtmnGhjUCtHY7lOHWC6fDmWjQ3M9IWS3XA=";
        openSha256 = "sha256-xt20WoLREf8NGoK9uIcHsMrHvoTInQWqE+Dn3X0U+d0=";
        settingsSha256 = "sha256-FNI2CPrH4Bwde4lHH4jiR8veuZLkz9mzJqnYfRRkMws=";
        persistencedSha256 = "sha256-VpnStvOPKS7teaUY3enObBuDSaS4F1p71ZyXBV8T8as=";
      };
      open = true;
      modesetting.enable = true;
      nvidiaSettings = false;
      videoAcceleration = true;
    };
  };
}
