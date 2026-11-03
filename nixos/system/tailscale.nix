{
  services = {
    tailscale = {
      enable = true;
      openFirewall = true;
      disableUpstreamLogging = true;
    };
  };
  networking.firewall.trustedInterfaces = [ "tailscale0" ];
}
