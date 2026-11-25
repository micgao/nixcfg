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
    accounts.puck.principals = [ "peer:1000" ];
    extraListen = [ "tailnet://:7297" ];
    defaults = {
      "peer:1000" = "micgao";
    };
  };
}
