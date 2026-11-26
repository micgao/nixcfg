# Puck's own always-on user services, moved out of hand-maintained unit files
# in /persist/puck/.config/systemd/user. Why each is shaped the way it is:
# docs/features.md#pucks-user-services.
{
  config,
  inputs,
  lib,
  pkgs,
  ...
}:
let
  system = pkgs.stdenv.hostPlatform.system;
  aven = inputs.llm-agents.packages.${system}.aven;
in
{
  # `systemd.user.services` lands in /etc/systemd/user, visible to every user,
  # and the wantedBy symlinks are shared too — so each unit is gated with
  # ConditionUser=puck: other users' managers skip it at default.target instead
  # of starting it.
  systemd.user.services = {
    aven-daemon = {
      description = "Aven sync daemon";
      wantedBy = [ "default.target" ];
      unitConfig = {
        ConditionUser = "puck";
        StartLimitIntervalSec = 0;
      };
      serviceConfig = {
        ExecStart = "${aven}/bin/aven --db ${config.users.users.puck.home}/.local/state/aven/db.sqlite daemon";
        Restart = "always";
        RestartSec = 30;
      };
    };

    # Distinct from the shared `protonmail-bridge` user unit that the nixpkgs
    # module (services.protonmail-bridge in base.nix) declares for whoever logs
    # into a graphical session — that one keeps serving micgao, untouched.
    # This one is puck's, bound to default.target so it runs headless.
    puck-protonmail-bridge = {
      description = "Proton Mail Bridge (puck's account)";
      documentation = [ "https://github.com/ProtonMail/proton-bridge" ];
      wantedBy = [ "default.target" ];
      after = [ "network-online.target" ];
      unitConfig.ConditionUser = "puck";
      environment = {
        # mkForce: user.nix gives every user unit a default PATH at the same
        # priority, and the shim's PATH deliberately replaces it wholesale, as
        # Environment=PATH= did in the hand-written unit.
        PATH = lib.mkForce "/persist/puck/.local/state/nix/profiles/profile/bin:/run/current-system/sw/bin:/usr/bin:/bin";
        XDG_RUNTIME_DIR = "/run/user/1001";
        DBUS_SESSION_BUS_ADDRESS = "unix:path=/run/user/1001/no-such-bus";
      };
      serviceConfig = {
        ExecStart = "${lib.getExe pkgs.protonmail-bridge} --noninteractive --log-level info";
        Restart = "always";
        RestartSec = 5;
      };
    };
  };
}
