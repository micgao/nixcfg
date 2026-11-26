{ pkgs, ... }:
{
  # pkgs is used by the tailscale-ssh unit below.
  services = {
    tailscale = {
      enable = true;
      openFirewall = true;
      disableUpstreamLogging = true;
    };
  };
  networking.firewall.trustedInterfaces = [ "tailscale0" ];

  # Tailscale SSH on this box: keyless tailnet-authenticated logins as the
  # house principals (slork, nova), admitted by tailnet ACL grant (Michael's
  # hand in the admin console — src the Pi and muse-1, dst this box, users
  # slork/nova). `tailscale set --ssh` persists in the daemon's state, but the
  # oneshot keeps the declaration true across reinstalls of the node state.
  # See nixos/system/users.nix for the slork and nova principal accounts.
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
