{ config, ... }:
{
  hardware = {
    i2c.enable = true;
    graphics = {
      enable = true;
      enable32Bit = true;
    };
    enableRedistributableFirmware = true;
  };

  services = {
    tuned = {
      enable = true;
      ppdSupport = true;
      settings = {
        daemon = true;
        dynamic_tuning = true;
        reapply_sysctl = true;
        update_interval = 60;
        sleep_interval = 10;
      };
      recommend = {
        latency-performance = { };
      };
      ppdSettings = {
        main = {
          default = "performance";
        };
        profiles = {
          power-saver = "powersave";
          balanced = "balanced";
          performance = "latency-performance";
        };
      };
    };
    scx-loader = {
      enable = true;
      config = {
        default_mode = "Auto";
      };
    };
  };
}
