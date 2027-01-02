{ ... }:
{
  networking.interfaces.wlan0.ipv4.addresses = [
    {
      address = "10.37.1.100";
      prefixLength = 24;
    }
  ];
}
