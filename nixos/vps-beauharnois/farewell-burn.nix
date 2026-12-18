{ pkgs, ... }:
{
  virtualisation.podman.enable = true;
  virtualisation.oci-containers = {
    backend = "podman";
    containers.at-warrior = {
      image = "atdr.meo.ws/archiveteam/warrior-dockerfile";
      ports = [ "127.0.0.1:8001:8001" ];
      volumes = [ "at-warrior-projects:/home/warrior/projects" ];
      autoStart = true;
    };
  };

  services.boinc = {
    enable = true;
    package = pkgs.boinc-headless;
  };
}
