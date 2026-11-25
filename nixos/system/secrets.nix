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
      # A file of its own, so editing it cannot touch the login passwords.
      "slork-chat/token" = {
        sopsFile = ../../secrets/slork-chat.yaml;
        mode = "0640";
        group = "users";
      };
    };
  };
}
