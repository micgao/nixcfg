# Muse gadget on the desktop (Linux Device SDK).
#
# See docs/musegadget.md. This is the bidirectional channel to Mira: the
# service stays connected to her, `musegadget chat` talks to her from a
# terminal, and `musegadget send-user-msg` lets programs on this machine
# send her messages.
#
# The service runs as root, like upstream's unit: it needs Bluetooth and
# the device credentials. Commands Mira runs execute as `runAs` below, not
# as root and not as micgao — puck has no sudo, which is the point. See
# nixos/system/users.nix for why puck exists as a separate principal.
{ lib, pkgs, ... }:

let
  # Change this one value to let Mira run commands as another account.
  runAs = "puck";
in
{
  # Bluetooth is only needed for pairing, but the service also needs
  # bluetoothd up to advertise. The GATT MTU is upstream's requirement
  # for the phone app: without ExchangeMTU = 256, pairing gets as far as
  # Wi-Fi and then the app reports "Couldn't connect".
  hardware.bluetooth = {
    enable = true;
    powerOnBoot = true;
    settings.GATT.ExchangeMTU = 256;
  };

  environment.systemPackages = [ pkgs.musegadget ];

  systemd.services.musegadget = {
    description = "Muse Home Link (Linux Device SDK)";
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" "bluetooth.target" ];
    wants = [ "network-online.target" ];

    # Dormant until paired: a rebuild before pairing must not leave the
    # service retrying forever. Same pattern as letta-server's
    # ConditionPathExists. Pairing creates /var/lib/musegadget/pairing.json.
    unitConfig.ConditionPathExists = "/var/lib/musegadget/pairing.json";

    serviceConfig = {
      Environment = [
        "PYTHONUNBUFFERED=1"
        "MUSEGADGET_RUN_AS=${runAs}"
      ];
      ExecStart = "${lib.getExe pkgs.musegadget} run";
      RuntimeDirectory = "musegadget";
      RuntimeDirectoryMode = "0755";
      # Upstream's state: identity.json, pairing.json, sdk_token.
      # /var/lib/musegadget is persisted in nixos/storage/ephemeral-root.nix;
      # without that entry a reboot would unpair the device.
      StateDirectory = "musegadget";
      StateDirectoryMode = "0700";
      Restart = "always";
      RestartSec = 5;
      # Exit 78: the trust store needs fixing first. Restart once it is.
      RestartPreventExitStatus = 78;
    };
  };
}
