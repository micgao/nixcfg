{ pkgs, ... }:
{
  services = {
    tailscale = {
      enable = true;
      openFirewall = true;
      disableUpstreamLogging = true;
    };
  };
  networking.firewall.trustedInterfaces = [ "tailscale0" ];

  systemd.services.tailscale-ssh = {
    description = "Enable Tailscale SSH (keyless, ACL-gated) on the tailnet interface";
    wantedBy = [ "tailscaled.service" ];
    after = [ "tailscaled.service" ];
    serviceConfig = {
      Type = "oneshot";
      ExecStart = "${pkgs.tailscale}/bin/tailscale set --ssh";
      RemainAfterExit = true;
    };
  };
}
