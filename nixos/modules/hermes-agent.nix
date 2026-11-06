# Upstream's Home Manager module (nix/homeManagerModules.nix) as NixOS user
# units. See docs/features.md#hermes-agent.
{
  inputs,
  config,
  lib,
  options,
  pkgs,
  ...
}:
let
  cfg = config.services.hermes-agent;
  common = import "${inputs.hermes-agent}/nix/moduleCommon.nix" { inherit lib; };
  package = common.effectivePackage cfg;
  home = config.users.users.${cfg.user}.home;
  managedSystem = "nixos";
  optionPath = "services.hermes-agent";

  tokenFile = cfg.backend.sessionTokenFile;
  desktopUsesService = cfg.backend.mode != "none" && tokenFile != null;

  # A menu launcher reads no shell profile, so the wrapper carries
  # HERMES_HOME. The token is read at start: --set would put it in the store.
  desktopPackage = cfg.desktop.package.override {
    extraEnv = {
      HERMES_HOME = cfg.hermesHome;
      HERMES_MANAGED = managedSystem;
    }
    // lib.optionalAttrs desktopUsesService {
      HERMES_DESKTOP_REMOTE_URL = "http://${cfg.backend.host}:${toString cfg.backend.port}";
    };
    extraRun = lib.optional desktopUsesService ''
      ${config.systemd.package}/bin/systemctl --user start hermes-backend.service || true
      if [ -r ${lib.escapeShellArg tokenFile} ]; then
        HERMES_DESKTOP_REMOTE_TOKEN="$(${pkgs.coreutils}/bin/tr -d '\r\n' < ${lib.escapeShellArg tokenFile})"
        export HERMES_DESKTOP_REMOTE_TOKEN
      else
        unset HERMES_DESKTOP_REMOTE_URL
      fi
    '';
  };

  setupScript = pkgs.writeShellScript "hermes-agent-setup" (
    common.mkStateScript {
      inherit pkgs cfg managedSystem;
      inherit (cfg) hermesHome workingDirectory;
      stateDirs = common.stateSubdirs;
      # One user owns this state; no group needs it.
      modes = lib.genAttrs [ "config" "env" "managed" "auth" "document" ] (_: "0600");
    }
    + lib.optionalString cfg.generateSessionToken ''
      if [ ! -s ${lib.escapeShellArg tokenFile} ]; then
        head -c 32 /dev/urandom | base64 | tr -d '/+=\n' > ${lib.escapeShellArg tokenFile}
      fi
    ''
  );

  mkUnit =
    {
      description,
      argv,
      environment ? { },
    }:
    {
      inherit description;
      wantedBy = lib.mkIf cfg.autoStart [ "default.target" ];
      # Setup is a oneshot without RemainAfterExit, so it reruns on every start.
      requires = [ "hermes-agent-setup.service" ];
      after = [ "hermes-agent-setup.service" ];
      path = common.processPath { inherit pkgs cfg; };
      environment =
        common.processEnvironment {
          inherit (cfg) hermesHome;
          inherit managedSystem;
        }
        // environment;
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
      generateSessionToken = lib.mkEnableOption ''
        a random backend session token in HERMES_HOME, made once by the setup
        unit, so the desktop app can reach the backend service
      '';
      desktop = {
        enable = lib.mkEnableOption "the Hermes Desktop app";
        package = lib.mkOption {
          type = lib.types.package;
          default = package.hermesDesktop;
          defaultText = lib.literalExpression "config.services.hermes-agent.package.hermesDesktop";
          description = "The hermes-desktop package; its wrapper gets HERMES_HOME and the backend URL.";
        };
      };
    };

  config = lib.mkIf cfg.enable (
    lib.mkMerge [
      {
        assertions =
          common.pluginNameAssertions { inherit cfg optionPath; }
          ++ common.workspaceFilesAssertions {
            inherit cfg optionPath;
            opt = options.services.hermes-agent.workingDirectory;
          }
          ++ common.backendBindAssertions { inherit cfg optionPath; }
          ++ [
            {
              assertion = cfg.generateSessionToken -> tokenFile != null;
              message = "${optionPath}.generateSessionToken needs backend.sessionTokenFile.";
            }
          ];

        services.hermes-agent = {
          settings.mcp_servers = lib.mkIf (cfg.mcpServers != { }) (common.mcpServersToConfig cfg.mcpServers);
          backend.sessionTokenFile = lib.mkIf cfg.generateSessionToken (
            lib.mkDefault "${cfg.hermesHome}/dashboard-token"
          );
        };

        users.users.${cfg.user}.packages = [
          package
        ]
        ++ cfg.extraPackages
        ++ lib.optional cfg.desktop.enable desktopPackage;

        systemd.user.services.hermes-agent-setup = {
          description = "Hermes Agent state setup";
          path = [
            pkgs.coreutils
            pkgs.findutils
          ];
          unitConfig.ConditionUser = cfg.user;
          serviceConfig = {
            Type = "oneshot";
            UMask = "0077";
            ExecStart = setupScript;
          };
        };
      }

      (lib.mkIf cfg.gateway.enable {
        systemd.user.services.hermes-agent = mkUnit {
          description = "Hermes Agent gateway";
          argv = common.gatewayArgv cfg;
        };
      })

      (lib.mkIf (cfg.backend.mode != "none") {
        systemd.user.services.hermes-backend = mkUnit {
          description = common.backendDescription cfg;
          argv = common.backendArgv { inherit pkgs cfg; };
          # A file: path, not the token; hermes reads the file at start.
          environment = common.backendSessionEnvironment { inherit cfg; };
        };
      })
    ]
  );
}
