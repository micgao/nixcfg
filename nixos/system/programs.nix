{ inputs, pkgs, ... }:
let
  system = pkgs.stdenv.hostPlatform.system;
in
{
  programs = {
    nano.enable = false;
    zsh.enable = true;
    nushell = {
      enable = true;
      plugins = with pkgs.nushellPlugins; [
        gstat
        query
        formats
      ];
    };
    ssh.startAgent = true;
    zoxide.enable = true;
    vivid.enable = true;
    bat.enable = true;
    direnv = {
      enable = true;
      nix-direnv.enable = true;
    };
    nix-index-database = {
      enable = true;
      comma.enable = true;
    };
    neovim = {
      enable = true;
      package = inputs.neovim.packages.${system}.default;
      defaultEditor = true;
      viAlias = true;
    };
    yazi = {
      enable = true;
      package = inputs.yazi.packages.${system}.default;
    };
  };
}
