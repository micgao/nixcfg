{ config, ... }:
{
  hardware = {
    nvidia-container-toolkit.enable = true;
    nvidia = {
      branch = "vulkan_beta";
      open = true;
      modesetting.enable = true;
      nvidiaSettings = false;
      videoAcceleration = true;
    };
  };
}
