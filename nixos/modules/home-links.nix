{ config, lib, ... }:

# Out-of-store symlinks in users' homes. See docs/features.md#home-links-home-linksnix
let
  inherit (lib) mkOption types;
in
{
  options.homeLinks = mkOption {
    type = types.attrsOf (types.attrsOf (types.strMatching "/[^[:space:]]*"));
    default = { };
    example = {
      alice.".config/foo/foo.conf" = "/srv/repo/foo.conf";
    };
    description = "Per user: path relative to home -> absolute out-of-store target.";
  };

  config = {
    assertions = lib.concatLists (
      lib.mapAttrsToList (
        user: links:
        map (path: {
          assertion = builtins.match "[^/[:space:]][^[:space:]]*" path != null;
          message = "homeLinks.${user}.\"${path}\" must be relative to home and contain no whitespace";
        }) (lib.attrNames links)
      ) config.homeLinks
    );

    systemd.user.tmpfiles.users = lib.mapAttrs (_: links: {
      rules = lib.mapAttrsToList (path: target: "L+ %h/${path} - - - - ${target}") links;
    }) config.homeLinks;
  };
}
