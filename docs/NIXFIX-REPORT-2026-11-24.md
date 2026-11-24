# nixfix report, branch puck/claude-nixfix (ea6d45c, on top of 3f18389)

Not deployed. Evals: XDDD -> "XDDD", vps-beauharnois -> "vps-beauharnois". Both toplevels
were built before a final docs-only amend. `.#nixosConfigurations.xddd` does not exist; the
attribute is `XDDD`. Task 3: the .nix code of all four edited modules is identical with
comments stripped, and the VPS derivation is unchanged by it.

## Before deploying
- Deploy with `sudo nixos-rebuild boot --flake .` and reboot: initrd ownership of
  /srv/goodfellow changed, and group and umask need a new login.
- muse is not in goodfellow. Once deployed, muse can no longer create entries directly in
  /srv/goodfellow or /srv/goodfellow/repos. Muse keeps existing repos, link/ and mailbox/.
  Adding muse to the group is one line if that is wrong.
- Existing files are not fixed by the config (why: docs/storage.md#shared-tree).
  New top-level repos get the group; existing ones stay in `users`, which puck and micgao
  both belong to. One-time repair, untested, only widening what the group can already read
  and skipping porch (muse):

      sudo find /srv/goodfellow/repos -path /srv/goodfellow/repos/porch -prune -o \
        -type d -perm -g+rx -exec chmod g+ws {} + -o -type f -perm -g+r -perm -u+w -exec chmod g+w {} +

- umask 002 covers micgao everywhere, not only /srv. micgao's home should be 0700, but ssh rejects
  new group-writable ~/.ssh/config and authorized_keys. nushell only inherits the umask.
- Programs that chmod explicitly (0600/0644) still defeat the umask.

## Outdated, not touched
- puck-listener: letta-server (pid 1078) holds the cron lease, so this is only a fallback.
  Probably removable. Comment corrected only. Its 1000 runtime dir was 0700 micgao, so the
  old "with these two vars it claims" claim could not be rechecked.
- Puck's services run with umask 022 and Group=puck although puck's primary group is
  `users`; their files are not group-writable for micgao.
- letta-server's GIT_CONFIG_GLOBAL hides puck's ~/.gitconfig, which also lists the
  nonexistent /srv/goodfellow/mailbox/puck/puck-constitution.
- puck.nix still binds ~/goodfellow-vault, a clone of the mailbox retired 2026-11-21. Real mailbox
  is not visible in the sandbox.
- slork-letta re-execs through $0, unlike the other wrappers.
- nixos/ai/recorder.sh is orphaned and its default /srv/goodfellow/crashlog is absent.
  puck.nix.simplified is an unimported draft.
- docs/puck-container.md (design-era shape; paths such as users/users.nix), docs/features.md
  sandbox section ("uid is 1000", heartbeat in container), docs/storage.md untouched there.
- `result` is committed to git. REVIEW-BRIEF-adaptive.md and SIMPLIFY-NOTES.md sit at root.
- /srv/goodfellow/repos/README.md is missing most repos, including succession.
- users.nix still says joining `users` buys muse only the mailbox, and narrates history.
- kiwi-haskell/dist-newstyle is world-writable.
- vps: puck and succession-candidates comments were otherwise left as is.
