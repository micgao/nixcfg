# Slork's door: the clients Puck and a human at a terminal use to reach
# her room. The wrappers (slork-door, slork-talk, slork-chat) are
# pkgs.slork-door; this file only installs them and declares their
# token. See docs/glue-law.md.
#
# The client body stays in /srv/goodfellow/slork-door, named as a
# string, not copied: that directory is outside this flake, pure
# evaluation refuses absolute paths outside it, and talk.mjs imports
# its SDK by absolute /srv/... paths, so a store copy would still
# depend on that directory. The wrappers fail by name if the body is
# missing, and run `node talk.mjs` so no shebang pins node's path.
#
# The door token is the sops secret `slork-door/token` below, owned by
# micgao and readable by goodfellow. It is a copy: the 4610 server's
# token is generated once, in puck's home (letta.nix's ExecStartPre),
# and never rotates. If that file is deleted and regenerated, this copy
# goes stale and both commands fail with an auth error: re-encrypt it
# (`sops secrets/slork-door.yaml`). The token opens Puck's whole
# server, not only her room.
#
# Her agent id, the token path and the server URL are set in
# pkgs/by-name/slork-door/package.nix; when her room moves, edit them
# there.
{ lib, pkgs, ... }:
{
  config = {
    # hiPrio so this slork-chat wins over any other on PATH.
    environment.systemPackages = [ (lib.hiPrio pkgs.slork-door) ];

    # One file of its own, so editing it cannot touch the login
    # passwords. goodfellow so puck's door callers keep reading it.
    sops.secrets."slork-door/token" = {
      sopsFile = ../../secrets/slork-door.yaml;
      owner = "micgao";
      group = "goodfellow";
      mode = "0440";
    };
  };
}
