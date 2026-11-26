# See docs/features.md#one-way-glass
{ pkgs, lib, ... }:
let
  root = "/persist/puck";
  one-way-glass = pkgs.writeShellApplication {
    name = "one-way-glass";
    runtimeInputs = with pkgs; [
      acl
      coreutils
      findutils
      gnugrep
    ];
    text = ''
      root=${root}
      secret=(
        -path "$root/.ssh/*" ! -name '*.pub' ! -name 'known_hosts*' ! -name config -type f -o
        -path "$root/.msmtprc" -o
        -path "$root/.gnupg/private-keys-v1.d" -o
        -path "$root/.password-store" -o
        -path "$root/.config/letta-app-server/token" -o
        -path "$root/.config/slork/app-server.token" -o
        -path "$root/.config/porch-chat/slork-token" -o
        -path "$root/.config/goodfellow/env" -o
        -path "$root/.config/antigravity/credential-user-scope" -o
        -path "$root/.config/protonmail" -o
        -path "$root/.local/share/protonmail" -o
        -path "$root/.local/share/agent-browser" -o
        -path "$root/.agent-browser/.encryption-key" -o
        -path "$root/.claude/.credentials.json" -o
        -path "$root/.claude/sessions/*.key" -o
        -path "$root/.codex/auth.json" -o
        -path "$root/.grok/auth.json" -o
        -path "$root/.gemini/antigravity-cli/antigravity-oauth-token" -o
        -path "$root/.ollama/id_ed25519" -o
        -path "$root/.fly/config.yml" -o
        -path '*/.letta/lc-local-backend/secrets' -o
        -path '*/.letta/lc-local-backend/providers/auth.json' -o
        -name Cookies -o
        -name 'Login Data'
      )
      # Files come and go during the walk; a vanished one is not a failure.
      find "$root" -xdev \( "''${secret[@]}" \) -prune -o -user puck ! -type l -print0 2>/dev/null |
        xargs -0r setfacl -m u:micgao:rX 2>/dev/null || true
      find "$root" -xdev \( "''${secret[@]}" \) -prune -o -user puck -type d -print0 2>/dev/null |
        xargs -0r setfacl -d -m u:micgao:rX 2>/dev/null || true

      # Take back grants a secret already carries, from an earlier run or from inheritance.
      leaks=0
      while IFS= read -r -d "" hit; do
        find "$hit" -xdev -user puck -type d -print0 2>/dev/null |
          xargs -0r setfacl -x u:micgao,d:u:micgao 2>/dev/null || true
        find "$hit" -xdev -user puck ! -type d ! -type l -print0 2>/dev/null |
          xargs -0r setfacl -x u:micgao 2>/dev/null || true
        if [ -e "$hit" ] && getfacl -cp "$hit" 2>/dev/null | grep '^user:micgao:' >/dev/null; then
          echo "still shared: $hit" >&2
          leaks=1
        fi
      done < <(find "$root" -xdev \( "''${secret[@]}" \) -prune -print0 2>/dev/null)

      getfacl -cp "$root" | grep '^user:micgao:r-x$' >/dev/null
      exit "$leaks"
    '';
  };
in
{
  systemd.services.one-way-glass = {
    description = "Give micgao read access to Puck's home";
    wantedBy = [ "multi-user.target" ];
    unitConfig.RequiresMountsFor = root;
    serviceConfig = {
      Type = "oneshot";
      User = "puck";
      Nice = 15;
      ExecStart = lib.getExe one-way-glass;
    };
  };
}
