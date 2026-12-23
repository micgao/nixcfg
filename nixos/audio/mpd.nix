{ ... }:
{
  services.mpd = {
    enable = true;
    user = "micgao";
    group = "users";
    # tailscale0 is trusted; Wi-Fi stays closed.
    openFirewall = false;
    settings = {
      music_directory = "/home/micgao/library";
      bind_to_address = "any";
      auto_update = "yes";
      audio_output = [
        {
          type = "pipewire";
          name = "RME ADI-2 DAC";
        }
      ];
    };
  };

  # PipeWire runs in micgao's user session; the output plugin connects there.
  systemd.services.mpd.environment = {
    XDG_RUNTIME_DIR = "/run/user/1000";
  };
}
