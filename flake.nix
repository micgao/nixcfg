{
  description = "NixOS config";
  inputs = {
    nixpkgs.url = "https://channels.nixos.org/nixpkgs-unstable/nixexprs.tar.zst";
    # private repo needs fixing
    # household.url = "github:micgao/household";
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
    hyprland.url = "github:hyprwm/Hyprland";
    wezterm.url = "github:wez/wezterm/?dir=nix";
    neovim.url = "github:nix-community/neovim-nightly-overlay";
    yazi.url = "github:sxyazi/yazi";
    fsel.url = "github:Mjoyufull/fsel";
    helium = {
      url = "github:oxcl/nix-flake-helium-browser";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    firefox-nightly.url = "github:nix-community/flake-firefox-nightly";
    llm-agents.url = "github:numtide/llm-agents.nix";
    claude-desktop.url = "github:patrickjaja/claude-desktop-extra";
    nixos-hardware.url = "github:NixOS/nixos-hardware";
    # Local checkout, currently on its feature/targeting branch.
    porch = {
      url = "path:/srv/goodfellow/repos/porch-gpui";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    rex.url = "https://pkgs.superlogical.com/rex/nix/snapshot.tar.gz";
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
      # aarch64 house box; deliberately outside `systems` above (x86_64 only).
      nixosConfigurations.pi = nixpkgs.lib.nixosSystem {
        system = "aarch64-linux";
        specialArgs = { inherit inputs; };
        modules = [ ./nixos/pi/configuration.nix ];
      };
      nixosConfigurations.XDDD = nixpkgs.lib.nixosSystem {
        specialArgs = { inherit inputs; };
        modules = [
          ./nixos/configuration.nix
        ];
      };
      # Succession trial second platform — DRAFT, not yet installed
      # (see nixos/vps-beauharnois/README.md).
      nixosConfigurations.vps-beauharnois = nixpkgs.lib.nixosSystem {
        system = "x86_64-linux";
        specialArgs = { inherit inputs; };
        modules = [ ./nixos/vps-beauharnois/configuration.nix ];
      };
    };
}
