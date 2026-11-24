# VPS disk layout, for nixos-anywhere. Simple by choice: one BIOS-boot partition,
# one ext4 root. Why BIOS and not the ESP+systemd-boot pattern: the box boots
# legacy (OVH's own image keeps an unused /boot/efi, but /sys/firmware/efi is
# absent — verified 2026-11-23), and nixos-anywhere's kexec installer inherits
# the running boot mode. grub on MBR-surrogate is the shape that matches the machine.
#
# Why not the desktop's ephemeral-root pattern: this box's value is its state
# (candidate backends, fire logs), which the trial wants to survive reboots without
# a persist-list discipline. Revisit only if the box starts mattering long-term.
#
# Device verified on the box 2026-11-23: /dev/sda (KVM QEMU disk; the stable
# by-id path is /dev/disk/by-id/scsi-0QEMU_QEMU_HARDDISK_drive-scsi0-0-0-0).
{ ... }:
{
  disko.devices = {
    disk = {
      main = {
        type = "disk";
        device = "/dev/sda";
        content = {
          type = "gpt";
          partitions = {
            bios-boot = {
              size = "1M";
              type = "EF02"; # BIOS boot partition — grub's MBR surrogate on GPT
            };
            root = {
              size = "100%";
              content = {
                type = "filesystem";
                format = "ext4";
                # Required: disko mounts this at /mnt for nixos-install.
                mountpoint = "/";
              };
            };
          };
        };
      };
    };
  };
}
