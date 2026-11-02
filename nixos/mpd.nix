{
  config,
  lib,
  pkgs,
  ...
}:
let
  # see docs/features.md#music-player-daemon
  port = 6600;
  mpdConfig = pkgs.writeText "mpd.conf" ''
    music_directory    "~/.media/music"
    playlist_directory "~/.local/state/mpd/playlists"
    db_file            "~/.local/state/mpd/database"
    state_file         "~/.local/state/mpd/state"
    sticker_file       "~/.local/state/mpd/sticker.sql"

    bind_to_address    "127.0.0.1"
    port               "${toString port}"
    restore_paused     "yes"
    auto_update        "yes"
    zeroconf_enabled   "no"

    audio_output {
      type "pipewire"
      name "PipeWire"
    }
  '';
in
{
  environment.systemPackages = [ pkgs.mpd ];

  systemd.user.services.mpd = {
    description = "Music Player Daemon";
    after = [ "pipewire.service" ];
    serviceConfig = {
      Type = "notify";
      ExecStart = "${lib.getExe pkgs.mpd} --systemd ${mpdConfig}";
      StateDirectory = [
        "mpd"
        "mpd/playlists"
      ];
      Restart = "on-failure";
    };
  };

  # systemd.user.sockets.mpd = {
  #   description = "Music Player Daemon socket";
  #   wantedBy = [ "sockets.target" ];
  #   listenStreams = [ "127.0.0.1:${toString port}" ];
  #   socketConfig.Backlog = 5;
  # };
}
