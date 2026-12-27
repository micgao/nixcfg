{ pkgs, ... }:
{
  # Semantic middle: lets GUI apps publish their accessibility trees (AT-SPI)
  # so an agent can read window structure by role/name/text instead of pixels.
  # Also drops NO_AT_BRIDGE=1 / GTK_A11Y=none that NixOS sets when this is off.
  services.gnome.at-spi2-core.enable = true;

  # Non-GNOME session: nothing sets org.a11y.Status.IsEnabled=true, and at-spi
  # defaults it to false, so the registry never starts. Set it at login.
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

  # Electron ignores that env var (measured: Obsidian stayed app+frame only),
  # but Electron apps do expose their page tree when the flag is on their own
  # argv. Wrap Obsidian here so its window (vault list, editor, buttons) shows
  # up like a Chromium page. Drop this overlay if the extra memory in Obsidian
  # is not wanted.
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
