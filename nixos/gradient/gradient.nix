{
  inputs,
  pkgs,
  ...
}:
{
  services.postgresql.package = pkgs.postgresql_19;

  environment.systemPackages = [
    inputs.gradient.packages.${pkgs.stdenv.hostPlatform.system}.gradient-cli
  ];

  services.gradient = {
    enable = true;
    domain = "gradient";
    serveUrl = "http://10.37.1.30";
    useTls = false;
    reverseProxy.nginx.manageTls = false;
    secrets = {
      jwtFile = "/var/lib/gradient-secrets/jwt";
      cryptFile = "/var/lib/gradient-secrets/crypt";
    };
    postgres = {
      enable = true;
      sharedBuffers = "2GB";
      effectiveCacheSize = "8GB";
    };
    worker = {
      enable = true;
      build = {
        maxConcurrent = 2;
        metrics = true;
      };
    };
    grantLocalWorkerToNewProjects = true;
    state = {
      users.micgao = {
        email = "micgao1@gmail.com";
        password_file = "/var/lib/gradient-secrets/admin-password";
        superuser = true;
      };
      projects.nixcfg = {
        created_by = "micgao";
        private_key_file = "/var/lib/gradient-secrets/nixcfg-ssh-key";
        public = true;
        teams = [
          {
            team = "server";
            role = "Admin";
            users = true;
            workers = true;
          }
        ];
      };
      caches.main = {
        created_by = "micgao";
        signing_key_file = "/var/lib/gradient-secrets/main-cache-key";
        projects = [ "nixcfg" ];
      };
      tasks.nixcfg = {
        project = "nixcfg";
        created_by = "micgao";
        repository = "https://github.com/micgao/nixcfg";
        wildcard = [
          "nixosConfigurations.*.config.system.build.toplevel"
          "packages.x86_64-linux.**"
          "checks.x86_64-linux.**"
          "formatter.x86_64-linux"
        ];
        triggers = [
          {
            type = "polling";
            config = {
              branch = "main";
              interval_secs = 300;
            };
          }
        ];
      };
    };
  };
}
