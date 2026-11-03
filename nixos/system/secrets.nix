# See docs/secrets.md
{
  sops = {
    defaultSopsFile = ../../secrets/secrets.yaml;
    age = {
      keyFile = "/persist/sops-nix/key.txt";
      sshKeyPaths = [ ];
    };
    gnupg.sshKeyPaths = [ ];
    secrets = {
      "passwords/root".neededForUsers = true;
      "passwords/micgao".neededForUsers = true;
    };
  };
}
