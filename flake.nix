{
  description = "NixOS config";
  inputs = {
    nixpkgs.url = "https://channels.nixos.org/nixpkgs-unstable/nixexprs.tar.zst";
    disko = {
      url = "github:nix-community/disko/latest";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    nix-index-database = {
      url = "github:nix-community/nix-index-database";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    sops-nix = {
      url = "github:Mic92/sops-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    helium = {
      url = "github:oxcl/nix-flake-helium-browser";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    stoop = {
      url = "github:micgao/stoop";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Source only, not a flake: pinned so Gradient's restricted evaluation
    # can fetch it as a flake.lock input. A builtins.fetchGit inside the
    # package fails there ("the input fetch failed") because eval fetches
    # are limited to inputs pinned in flake.lock. To take new work, bump
    # the rev here and run: nix flake update clappercp
    clappercp = {
      url = "github:micgao/clappercp/548c0a0ef0ff013782fceb21558da1de734f6d0d";
      flake = false;
    };
    fsel = {
      url = "github:Mjoyufull/fsel";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    firefox-nightly = {
      url = "github:nix-community/flake-firefox-nightly";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    wezterm.url = "github:wez/wezterm/?dir=nix";
    llm-agents.url = "github:numtide/llm-agents.nix";
    hyprland.url = "github:hyprwm/Hyprland";
    neovim.url = "github:nix-community/neovim-nightly-overlay";
    rex.url = "https://pkgs.superlogical.com/rex/nix/snapshot.tar.gz";
    rex-rune = {
      url = "github:shuv1337/rex-rune/v0.23.1";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { self, nixpkgs, ... }@inputs:
    let
      systems = [ "x86_64-linux" ];
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              config.allowUnfree = true;
              overlays = [ self.overlays.default ];
            }
          )
        );
    in
    {
      overlays.default =
        final: prev:
        import ./pkgs {
          inherit (prev) lib;
          callPackage = final.newScope { inherit inputs; };
        };
      formatter = forAllSystems (pkgs: pkgs.nixfmt-tree);
      packages = forAllSystems (
        pkgs:
        nixpkgs.lib.genAttrs (builtins.attrNames (builtins.readDir ./pkgs/by-name)) (name: pkgs.${name})
      );
      nixosConfigurations.XDDD = nixpkgs.lib.nixosSystem {
        specialArgs = { inherit inputs; };
        modules = [ ./nixos/configuration.nix ];
      };
      nixosConfigurations.vps-beauharnois = nixpkgs.lib.nixosSystem {
        system = "x86_64-linux";
        specialArgs = { inherit inputs; };
        modules = [ ./nixos/vps-beauharnois/configuration.nix ];
      };
    };
}
