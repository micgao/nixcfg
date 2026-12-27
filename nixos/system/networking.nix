{ ... }:
{
  # Extra fixed addresses, on top of whatever DHCP hands out.
  #
  # wlan0's DHCP address comes from iwd's built-in client (base.nix sets
  # networking.wireless.iwd with EnableNetworkConfiguration). This file adds
  # a fixed address, 10.37.1.100, that the desktop carries alongside its
  # DHCP lease on every boot.
  networking.interfaces.wlan0.ipv4.addresses = [
    {
      address = "10.37.1.100";
      prefixLength = 24;
    }
  ];
}
