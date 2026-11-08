{
  services = {
    pipewire = {
      enable = true;
      audio.enable = true;
      alsa.enable = true;
      alsa.support32Bit = true;
      pulse.enable = true;
      # jack.enable deliberately NOT set. It is deprecated for good reason: it
      # exports a global LD_LIBRARY_PATH so JACK clients find PipeWire's shim,
      # which leaks into every process on the machine. Nothing in this config
      # uses JACK (checked 2026-11-07: no jack2, qjackctl, ardour, carla,
      # yabridge or reaper), so the flag bought nothing but impurity. If a JACK
      # client is ever wanted, wrap that one program with `pw-jack` from
      # pkgs.pipewire.jack instead of restoring this.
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
