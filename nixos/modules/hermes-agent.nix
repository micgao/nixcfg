# Upstream's Home Manager module, ported to NixOS user units; see docs/features.md#hermes-agent
{ inputs, config, lib, options, pkgs, ... }:
let
  cfg = config.services.hermes-agent;
  common = import "${inputs.hermes-agent}/nix/moduleCommon.nix" { inherit lib; };
  package = common.effectivePackage cfg;
  home = config.users.users.${cfg.user}.home;

  setupScript = pkgs.writeShellScript "hermes-agent-setup" (common.mkStateScript {
    inherit pkgs cfg;
    inherit (cfg) hermesHome workingDirectory;
    stateDirs = common.stateSubdirs;
    managedSystem = "nixos";
    modes = {
      config = "0600";
      env = "0600";
      managed = "0600";
      auth = "0600";
      document = "0600";
    };
  });

  mkUnit = description: argv: {
    inherit description;
    requires = [ "hermes-agent-setup.service" ];
    after = [ "hermes-agent-setup.service" ];
    path = common.processPath { inherit pkgs cfg; };
    environment = common.processEnvironment {
      inherit (cfg) hermesHome;
      managedSystem = "nixos";
    };
    unitConfig.ConditionUser = cfg.user;
    serviceConfig = {
      ExecStart = lib.escapeShellArgs argv;
      WorkingDirectory = cfg.workingDirectory;
      Restart = cfg.restart;
      RestartSec = cfg.restartSec;
      UMask = "0077";
      NoNewPrivileges = true;
      PrivateTmp = true;
    };
  };
in
{
  options.services.hermes-agent =
    common.sharedOptions {
      defaultPackage = inputs.hermes-agent.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultPackageText = lib.literalExpression "inputs.hermes-agent.packages.\${system}.default";
      defaultWorkingDirectory = home;
      defaultWorkingDirectoryText = lib.literalExpression "config.users.users.\${cfg.user}.home";
    }
    // {
      user = lib.mkOption {
        type = lib.types.str;
        description = "The one user whose user manager runs the units.";
      };
      hermesHome = lib.mkOption {
        type = lib.types.str;
        default = "${home}/.hermes";
        defaultText = lib.literalExpression ''"''${home}/.hermes"'';
        description = "HERMES_HOME. The CLI defaults to ~/.hermes too.";
      };
      gateway.enable = lib.mkEnableOption "the messaging gateway and cron scheduler";
      autoStart = lib.mkEnableOption "starting the units at login";
    };

  config = lib.mkIf cfg.enable (lib.mkMerge [
    (lib.mkIf (cfg.mcpServers != { }) {
      services.hermes-agent.settings.mcp_servers = common.mcpServersToConfig cfg.mcpServers;
    })

    {
      assertions =
        common.pluginNameAssertions { inherit cfg; optionPath = "services.hermes-agent"; }
        ++ common.workspaceFilesAssertions {
          inherit cfg;
          opt = options.services.hermes-agent.workingDirectory;
          optionPath = "services.hermes-agent";
        }
        ++ common.backendBindAssertions { inherit cfg; optionPath = "services.hermes-agent"; };

      users.users.${cfg.user}.packages = [ package ] ++ cfg.extraPackages;

      systemd.user.services.hermes-agent-setup = {
        description = "Hermes Agent state setup";
        path = [ pkgs.coreutils pkgs.findutils ];
        unitConfig.ConditionUser = cfg.user;
        serviceConfig = {
          Type = "oneshot";
          UMask = "0077";
          ExecStart = setupScript;
        };
      };
    }

    (lib.mkIf cfg.gateway.enable {
      systemd.user.services.hermes-agent = mkUnit "Hermes Agent gateway" (common.gatewayArgv cfg)
        // lib.optionalAttrs cfg.autoStart { wantedBy = [ "default.target" ]; };
    })

    (lib.mkIf (cfg.backend.mode != "none") {
      systemd.user.services.hermes-backend = mkUnit (common.backendDescription cfg) (common.backendArgv { inherit pkgs cfg; })
        // lib.optionalAttrs cfg.autoStart { wantedBy = [ "default.target" ]; };
    })
  ]);
}
