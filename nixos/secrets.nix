# See docs/secrets.md
{
  sops = {
    defaultSopsFile = ../secrets/secrets.yaml;
    age = {
      keyFile = "/persist/var/lib/sops-nix/key.txt";
      sshKeyPaths = [ ];
    };
    gnupg.sshKeyPaths = [ ];
    secrets = {
      "passwords/root".neededForUsers = true;
      "passwords/micgao".neededForUsers = true;
    };
  };

  persist.directories = [
    { path = "/var/lib/sops-nix"; mode = "0700"; bind = false; }
  ];
}
