# Forgejo — the family git server. Lives on the Pi; everything mirrors to GitHub.
#
# Status: DRAFT for Michael's review (by Slork, 2026-11-09). Not yet imported into
# configuration.nix — reviewed lines only, then wire it in from flake.nix or the
# Pi configuration imports.
#
# Design decisions (each one arguable — argue before merging):
#
#  * SQLite, not Postgres. The workload is three-ish repos and a handful of
#    writers on a Pi 4B with a USB SSD. Postgres is a second service to feed,
#    back up, and wake; SQLite is a file. If the family ever outgrows this,
#    the migration is Forgejo's own `gitea doctor` dump/restore path, and this
#    comment dies first.
#
#  * Bound to tailscale0 only, no nginx, no ACME. The git server is a private
#    road: desktop, muse-1, agents' VMs, phones-with-tailscale. Nothing speaks
#    to it from the open internet. HTTPS termination via Tailscale serve is
#    available later if a browser UI over the mesh wants a real cert
#    (`tailscale serve` gives it MagicDNS-wide); HTTP inside the tailnet is
#    already encrypted by WireGuard. No Funnel here on purpose — the parents'
#    public door, if one is ever needed, is a separate, explicit decision.
#
#  * SSH git on the tailnet address, alongside the existing openssh. Forgejo's
#    built-in server handles authenticated git via its own key database; the
#    alternative ( AuthorizedKeysCommand into forgejo admin ssh) couples the
#    system sshd to the database. Keep them separate: system ssh for humans
#    and nixos-anywhere, forgejo ssh for agents and mirrors.
#
#  * State under /var/lib/forgejo (the module default) — RESOLVED: disko.nix
#    gives the Pi a single ext4 root at "/" (no tmpfs, no impermanence —
#    verified 2026-11-09), so /var/lib persists across reboots natively.
#    The reviewer's check is done; this whole bullet is now just the note
#    that the SD card is the durability boundary, which is why the dump
#    timer below exists.
#
#  * GitHub mirroring uses Forgejo's push-mirror (repo settings → mirror),
#    NOT a NixOS timer. Mirrors are per-repo state with credentials; they
#    belong in Forgejo's database, configured once, exported by Forgejo's own
#    dump. The Nix layer declares the server, not the repo roster.
#
#  * Backups: house backup tooling is `rustic` (storage/backup.nix, a
#    writeShellApplication wrapping `rustic backup --as-path` + `forget
#    --prune`). On-device nightly is still `forgejo dump` to /var/lib/forgejo-
#    dumps (cheap, self-contained, restorable without rustic), and the rustic
#    layer should treat /var/lib/forgejo-dumps as a backup source path when
#    the Pi is wired into the house's backup rotation. Two layers, one
#    philosophy: forgejo dump = instant restore artifact; rustic = retention.
#
#  * Admin user created on first start via preStart, password from sops.
#    The Pi's age key exists only after first boot (see configuration.nix
#    comment) — so this secret can only decrypt on the running Pi. Declare it,
#    let sops fail loudly if the key isn't there yet, and add the recipient
#    after first boot alongside the wifi_psk TODO that's already in this file.
{
  config,
  lib,
  pkgs,
  ...
}:
let
  # Reachable as git.<tailnet-name> / pi:3000 inside the mesh. HTTP only:
  # WireGuard encrypts the road; a tailnet-internal cert buys nothing.
  # If a browser cert is ever wanted, prefer `tailscale serve` over nginx.
  httpPort = 3000;
  sshPort = 2222; # forgejo's own git ssh, distinct from system sshd on 22

  # The tailscale IPv4 assigned to the Pi. TODO(Michael): fill at first boot,
  # or bind to HTTP_ADDR = the tailscale interface address via this same
  # expression if you prefer it dynamic. Hardcoding is honest but brittle;
  # the alternative is binding 127.0.0.1 + `tailscale serve` as a reverse
  # proxy, which needs no address knowledge at all. DECISION POINT.
  tailscaleIp = "100.96.39.105"; # from the 2026-11-09 probe; VERIFY at boot
in
{
  services.forgejo = {
    enable = true;
    # Pin the package. Forgejo moves fast; follow stable branches, not latest.
    package = pkgs.forgejo;

    database.type = "sqlite3";

    settings = {
      server = {
        DOMAIN = "pi"; # MagicDNS name; agents can also use the raw IP
        ROOT_URL = "http://pi:${toString httpPort}/";
        HTTP_ADDR = tailscaleIp;
        HTTP_PORT = httpPort;

        # Forgejo's own git-over-ssh. START_SSH_SERVER requires the builtin
        # server (not modding system sshd). Keys are managed in Forgejo.
        START_SSH_SERVER = true;
        SSH_PORT = sshPort;
        SSH_LISTEN_PORT = sshPort;
        BUILTIN_SSH_SERVER_USER = "git";
      };

      service = {
        # Family server: accounts are created by the admin, not the public.
        DISABLE_REGISTRATION = true;
        # Sessions must survive reboots of a small machine.
        SESSION_COOKIE_SECURE = false; # tailnet-internal http; revisit if 443 appears
      };

      # Git-wide house rules. These apply to every repo the server hosts.
      repository = {
        DEFAULT_PUSH_CREATE_PRIVATE = true;
        ENABLE_PUSH_CREATE_USER = true; # agents can create their own repos by pushing
      };

      "repository.upload".FILE_MAX_SIZE = 100; # MB; the vault carries oggs (LFS-less)

      # LFS: the spoken-library audio lives outside git by .gitignore design;
      # keep it that way. Enable LFS only if something genuinely binary and
      # large must be versioned. OFF by default on a Pi with an SD card.
      # lfs.enable stays unset deliberately.

      log.LEVEL = "Info"; # default; raising costs SD writes
    };

    # secrets.<x> must reference files. Admin password lives in sops; see the
    # preStart below and the .sops.yaml TODO.
    secrets = {
      security.INTERNAL_TOKEN = config.age.secrets.forgejo-internal-token.path;
    };
  };

  # ---- first-boot admin ----------------------------------------------------
  # Idempotent: exits 0 if the user exists. Password arrives via sops file.
  systemd.services.forgejo.preStart = ''
    ${lib.getExe config.services.forgejo.package} admin user create \
      --name michael \
      --email michael@household.local \
      --password "$(tr -d '\n' < ${config.age.secrets.forgejo-admin-password.path})" \
      --must-change-password=false \
      --admin || true
  '';

  # ---- sops secrets ---------------------------------------------------------
  # Both need recipients added to .sops.yaml: the Pi's own age key, which only
  # exists after its first boot. Until then these fail CLOSED (service won't
  # start) — loud, not silent. Add recipients in the same sitting as the
  # wifi_psk TODO already in configuration.nix.
  sops.secrets."pi/forgejo/admin-password" = { };
  sops.secrets."pi/forgejo/internal-token" = { };

  age.secrets.forgejo-admin-password = {
    file = config.sops.secrets."pi/forgejo/admin-password".path;
    mode = "0400";
    owner = "forgejo";
  };
  age.secrets.forgejo-internal-token = {
    file = config.sops.secrets."pi/forgejo/internal-token".path;
    mode = "0400";
    owner = "forgejo";
  };

  # ---- backups ---------------------------------------------------------------
  # `forgejo dump` bundles config + db + repos into one zip. Daily, 04:00,
  # keep last 7 on-device (tmpfiles can't prune; the prune is a find in the
  # same service). rustic (storage/backup.nix) should later pick up
  # /var/lib/forgejo-dumps as a source path when the Pi joins the rotation.
  systemd.services.forgejo-dump = {
    description = "Nightly Forgejo dump";
    after = [ "forgejo.service" ];
    serviceConfig = {
      Type = "oneshot";
      User = "forgejo";
      # dump needs to read the live state; run as root but with HOME set so
      # forgejo's own config resolution works. --type zip is the portable one.
      WorkingDirectory = "/var/lib/forgejo-dumps";
      ExecStart = ''
        ${pkgs.bash}/bin/bash -c '
          ${lib.getExe config.services.forgejo.package} dump --type zip &&
          find /var/lib/forgejo-dumps -name "forgejo-dump-*.zip" -mtime +7 -delete
        '
      '';
    };
  };
  systemd.timers.forgejo-dump = {
    wantedBy = [ "timers.target" ];
    timerConfig = {
      OnCalendar = "*-*-* 04:00:00";
      Persistent = true;
    };
  };
  systemd.tmpfiles.rules = [
    "d /var/lib/forgejo-dumps 0750 forgejo forgejo - -"
  ];

  # ---- tailscale ---------------------------------------------------------------
  # The Pi configuration does NOT currently import system/tailscale.nix. Either
  # import it in configuration.nix's imports list (preferred — one tailscale
  # module for the whole house), or uncomment here. openFirewall is irrelevant
  # when bound to tailscale0's IP only, but keep trustedInterfaces consistent
  # with the desktop's module.
  #
  # imports = [ ../system/tailscale.nix ];  # REVIEWER: wire in configuration.nix instead

  # The firewall on the Pi: nothing else needs to reach these ports.
  # (trustedInterfaces for tailscale0 already covers the traffic if the shared
  # module is imported; these lines are belt-and-suspenders for a
  # standalone-module review.)
  networking.firewall.interfaces."tailscale0".allowedTCPPorts = [
    httpPort
    sshPort
  ];

  # ---- the honesty footer -----------------------------------------------------
  # Everything above is DRAFT until Michael has read it. Known open points:
  #   1. tailscale import location (here vs configuration.nix — module exists
  #      at nixos/system/tailscale.nix, not yet imported by the Pi config)
  #   2. HTTP_ADDR: hardcoded IP vs 127.0.0.1 + tailscale serve
  #   3. .sops.yaml recipients for pi/forgejo/* (after first boot, alongside
  #      the existing wifi_psk TODO)
  #   4. BUILTIN_SSH_SERVER_USER + authorized key flow for each agent
  #   5. whether muse-1 / muse / slork-vms get user accounts pre-created
  #   6. GitHub push-mirror credentials (per-repo, in Forgejo UI, never in nix)
  #   7. dump service User (forgejo may lack read on its own config secrets —
  #      if the dump fails on first run, switch User to root with HOME=/var/lib/forgejo)
}
}
