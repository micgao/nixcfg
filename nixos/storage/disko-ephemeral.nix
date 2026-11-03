{
  disko.devices = {
    disk = {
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
                    mountOptions = [
                      "compress=zstd"
                      "noatime"
                      "ssd"
                    ];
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
