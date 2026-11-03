{
  services = {
    pipewire = {
      enable = true;
      audio.enable = true;
      alsa.enable = true;
      alsa.support32Bit = true;
      pulse.enable = true;
      jack.enable = true;
      wireplumber.enable = true;
      socketActivation = true;
      extraConfig = {
        pipewire = {
          "50-hq-audio" = {
            "context.properties" = {
              "cpu.zero.denormals" = true;
              "default.clock.rate" = 48000;
              "default.clock.allowed-rates" = [
                44100
                48000
                88200
                96000
                176400
                192000
                352800
                384000
                705600
                768000
              ];
              "default.clock.quantum" = 1024;
              "default.clock.min-quantum" = 512;
              "default.clock.max-quantum" = 8192;
              "settings.check-quantum" = true;
              "settings.check-rate" = true;
            };
          };
        };
      };
    };
  };
}
