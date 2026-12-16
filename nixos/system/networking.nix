{ ... }:
{
  # Extra fixed addresses, on top of whatever DHCP hands out.
  #
  # wlan0's DHCP address comes from iwd's built-in client (base.nix sets
  # networking.wireless.iwd with EnableNetworkConfiguration). This file adds
  # the one fixed address the rest of the house relies on: Tally's etcd
  # voter binds and advertises 10.37.1.100 (see nixos/ai/tally.nix), so the
  # desktop must carry it alongside its DHCP lease, on every boot.
  networking.interfaces.wlan0.ipv4.addresses = [
    {
      address = "10.37.1.100";
      prefixLength = 24;
    }
  ];
}
