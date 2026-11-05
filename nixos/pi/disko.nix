# Pi 4B SD card, for nixos-anywhere. Why ext4 and the firmware copy: ./README.md
{ config, pkgs, ... }:
let
  # Pi 4B subset of the config.txt in nixpkgs' sd-image-aarch64.nix.
  configTxt = pkgs.writeText "config.txt" ''
    kernel=u-boot.bin
    arm_64bit=1
    enable_uart=1
    avoid_warnings=1

    [pi4]
    enable_gic=1
    armstub=armstub8-gic.bin
    disable_overscan=1
    arm_boost=1
  '';
  fw = "${pkgs.raspberrypifw}/share/raspberrypi/boot";
in
{
  disko.devices = {
    disk = {
      sd = {
        type = "disk";
        # >>> EDIT ME before installing. Run ON THE PI (a USB reader gives a usb-… id):
        #   ls -l /dev/disk/by-id/ | grep -i mmc
        # Take the whole-disk entry, not a -partN one.
        device = "/dev/disk/by-id/mmc-REPLACE_ME";
        content = {
          type = "gpt";
          partitions = {
            boot = {
              size = "512M";
              type = "EF00";
              content = {
                type = "filesystem";
                format = "vfat";
                mountpoint = "/boot";
                mountOptions = [ "umask=0077" ];
                # disko makes an empty FAT; the boot ROM needs firmware + U-Boot on it.
                postMountHook = ''
                  dst=${config.disko.rootMountPoint}/boot
                  cp ${fw}/{bootcode.bin,fixup4*.dat,start4*.elf,bcm2711-rpi-4-b.dtb} "$dst"/
                  cp ${pkgs.ubootRaspberryPi4_64bit}/u-boot.bin "$dst"/u-boot.bin
                  cp ${pkgs.raspberrypi-armstubs}/armstub8-gic.bin "$dst"/armstub8-gic.bin
                  cp ${configTxt} "$dst"/config.txt
                '';
              };
            };
            root = {
              size = "100%";
              content = {
                type = "filesystem";
                format = "ext4";
                mountpoint = "/";
                mountOptions = [ "noatime" ];
              };
            };
          };
        };
      };
    };
  };
}
