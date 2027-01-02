{ pkgs, ... }:
{
  services.gnome.at-spi2-core.enable = true;

  systemd.user.services.at-spi-is-enabled = {
    description = "Enable AT-SPI accessibility status";
    wantedBy = [ "graphical-session.target" ];
    after = [ "at-spi-dbus-bus.service" ];
    wants = [ "at-spi-dbus-bus.service" ];
    partOf = [ "graphical-session.target" ];
    serviceConfig = {
      Type = "oneshot";
      ExecStart = "${pkgs.systemd}/bin/busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b true";
    };
  };

  environment.systemPackages = [ pkgs.wtype ];

  nixpkgs.overlays = [
    (final: prev: {
      obsidian = prev.symlinkJoin {
        name = "obsidian-a11y";
        paths = [ prev.obsidian ];
        nativeBuildInputs = [ prev.makeWrapper ];
        postBuild = ''
          wrapProgram $out/bin/obsidian --add-flags "--force-renderer-accessibility"
        '';
      };
    })
  ];
}
