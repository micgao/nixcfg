{
  config,
  lib,
  pkgs,
  ...
}:
{
  hardware = {
    nvidia = {
      branch = "bleeding_edge";
      open = true;
      modesetting.enable = true;
      nvidiaSettings = false;
      videoAcceleration = true;
    };
  };
}
