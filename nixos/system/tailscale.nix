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

  # Tailscale SSH: keyless logins, admitted by the tailnet ACL (set in the
  # admin console, not here). `tailscale set --ssh` persists in tailscaled's
  # state; this oneshot re-asserts it if that state is ever lost.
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
