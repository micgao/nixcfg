{
  services = {
    tailscale = {
      enable = true;
      openFirewall = true;
      extraSetFlags = [ "--ssh" ];
      disableUpstreamLogging = true;
    };
  };
  networking.firewall.trustedInterfaces = [ "tailscale0" ];
}
