# Farewell burn: public-good background work for this box's last weeks
# (paid until 23 Dec 2026, then cancelled). Two tenants:
#
# - ArchiveTeam Warrior, in a Podman container: distributed web
#   archiving. Mostly drinks bandwidth, picks its own projects from the
#   ArchiveTeam tracker, needs no account. The web UI binds loopback
#   only — reach it over an SSH tunnel, never the public firewall.
# - A BOINC client for the idle CPU. It runs unattached until Michael
#   picks a project and attaches it by hand
#   (boinccmd --project_attach <url> <key>); an unattached client does
#   nothing, on purpose.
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
