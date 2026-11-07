# Puck in a container — stage 1: isolation, no user split.
#
# Design and the reasoning: docs/puck-container.md. Read that before changing
# this file; the parts that look odd (the bind mounts, the tmpfiles link) are
# there for reasons recorded there.
#
# Stage 1 runs Puck as micgao inside a namespace. That gives a separate network
# and a disposable image, but NOT a separate uid: through the /home bind mount
# Puck can still write his own memory. Turning the constitution's agreement
# rules into locks needs stage 2 (own user), which is deliberately a second
# rebuild so that a failure is unambiguous.
{ pkgs, config, lib, ... }:
let
  # Everything Puck's state depends on lives under /home/micgao today. The
  # container mounts it in rather than copying, so the image can be destroyed
  # without touching the memory (see docs/storage.md: / is wiped every boot,
  # so nothing important may live in the container's own writable layer).
  puckHome = "/home/micgao";

  # Bind the state read-write. Listed explicitly rather than mounting all of
  # /home so that the container cannot reach unrelated personal data.
  #
  # SSH: only the deploy key and known_hosts, not the whole directory. The
  # memory repo pins this key (core.sshCommand, IdentitiesOnly), so the
  # container has no use for id_ed25519 — the one that can push anywhere
  # Michael can. Bind the directory instead of these two files and an upstream
  # compromise inherits every credential on the machine.
  binds = [
    "${puckHome}/.letta"
    "${puckHome}/.config/letta"
    "${puckHome}/.ssh/puck_memfs_ed25519"
    "${puckHome}/.ssh/known_hosts"
    # The vault is Michael's: Puck writes letters into it, Michael writes back.
    # Stage 2 will need a shared group for this; today it works because both
    # sides are micgao.
    "${puckHome}/.obsidian/Goodfellow"
  ];
in
{
  # A systemd-nspawn container: no daemon to keep running, and its unit model is
  # the same one the rest of the host uses. Podman was the alternative; it buys
  # rootless operation we do not need while both sides are the same uid.
  containers.puck = {
    autoStart = false; # Stage 1: started by hand until it is proven.
    ephemeral = false;

    # The image is disposable; state comes from the binds below.
    bindMounts = lib.listToAttrs (
      map (path: {
        name = path;
        value = {
          hostPath = path;
          isReadOnly = false;
        };
      }) binds
    );

    # Separate network namespace by default, which is the point: a compromised
    # upstream service reaches the container, not the LAN. Deferred: stage 1
    # keeps host networking so the container can reach the model APIs and
    # Telegram without a DNS/proxy design. Turn this on when Tailscale is wired
    # in, and revisit before any third-party integration is added. See "Open"
    # in docs/puck-container.md — the blast-radius benefit is not banked until
    # this flips.
    privateNetwork = false;

    config = {
      system.stateVersion = config.system.stateVersion;

      # Puck's toolchain as it exists on the host. Kept minimal; anything
      # missing is a bug in this list, not a reason to add host access.
      environment.systemPackages = with pkgs; [
        letta-code
        git
        openssh
        nodejs
        ripgrep
        curl
      ];

      # The NixOS sandbox probe. letta-code runs
      # `bwrap --ro-bind / / --unshare-user /bin/true`; NixOS has no /bin/true,
      # so the probe fails and the memory subagent runs unsandboxed. The host
      # works around this with a tmpfiles link (docs/features.md#letta); the
      # container needs its own, since it does not inherit the host's /bin.
      systemd.tmpfiles.rules = [
        "L+ /bin/true - - - - ${pkgs.coreutils}/bin/true"
      ];

      # A user matching the host's, so the bind-mounted files are owned by
      # someone the container recognises. Stage 2 replaces this with a real
      # `puck` user and an idmapped mount.
      users.users.micgao = {
        isNormalUser = true;
        uid = 1000;
        group = "users";
        home = puckHome;
      };
      users.groups.users.gid = 100;
    };
  };
}
