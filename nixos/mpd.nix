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
    music_directory    "$HOME/.media/music"
    playlist_directory "$XDG_STATE_HOME/mpd/playlists"
    db_file            "$XDG_STATE_HOME/mpd/database"
    state_file         "$XDG_STATE_HOME/mpd/state"
    sticker_file       "$XDG_STATE_HOME/mpd/sticker.sql"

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

  systemd.user.sockets.mpd = {
    description = "Music Player Daemon socket";
    wantedBy = [ "sockets.target" ];
    listenStreams = [ "127.0.0.1:${toString port}" ];
    socketConfig.Backlog = 5;
  };
}
