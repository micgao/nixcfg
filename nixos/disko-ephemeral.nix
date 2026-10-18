# The SK Hynix on its own, so disko can (re)format it without touching the
# RAID0 in disko-config.nix:
#   sudo nix run github:nix-community/disko/latest -- --mode destroy nixos/disko-ephemeral.nix
#   sudo nix run github:nix-community/disko/latest -- --mode format nixos/disko-ephemeral.nix
{
  disko.devices = {
    disk = {
      # Holds nothing that survives a reboot: the root subvolume is recreated
      # empty in the initrd on every boot (see ephemeral-root.nix), so this
      # drive stays out of the RAID0 and losing it loses no data.
      ephemeral = {
        type = "disk";
        device = "/dev/disk/by-id/nvme-SKHynix_HFS256GD9TNI-L2B0B_CS04N5942136C771T";
        content = {
          type = "gpt";
          partitions = {
            root = {
              size = "100%";
              content = {
                type = "btrfs";
                extraArgs = [ "-f" ];
                subvolumes = {
                  "root" = {
                    mountpoint = "/";
                    mountOptions = [ "compress=zstd" "noatime" "ssd" ];
                  };
                };
              };
            };
          };
        };
      };
    };
  };
}
