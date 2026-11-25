{ ... }:
{
  # Rex (Superlogical) — the system-wide login server. One root process
  # identifies callers and runs a Rex server per account, as that account:
  # micgao's sessions run as micgao. The shared-server mode
  # (services.rex.enable) is deliberately not used: it would run every
  # workload as a dedicated rex user.
  services.rex.loginServer = {
    enable = true;
    accounts.micgao.principals = [ "peer:1000" ];
    # peer:1000 is for local calls. identified is for callers over Serve, with the household
    # tailnet as the boundary. Tagged devices (this host is one) have no identity over Serve.
    accounts.puck.principals = [
      "peer:1000"
      "identified"
    ];
    tailscaleServe.enable = true;
    defaults = {
      "peer:1000" = "micgao";
    };
  };
}
