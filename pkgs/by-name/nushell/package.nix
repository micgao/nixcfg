{
  nushellStock,
  fetchFromGitHub,
  aws-lc,
}:
nushellStock.overrideAttrs (old: {
  version = "0.118.1";
  src = fetchFromGitHub {
    owner = "skyegao-muse";
    repo = "nushell";
    rev = "cdc8a66faf9675d9b7e0bb6a5d09625c5b998b1a";
    hash = "sha256-TWMzPPrdkAq7nWyw/GJl+n6ed+5AezTkJOzCEg357Yc=";
  };
  cargoHash = "sha256-F462Rr5ixeKTWTck1kpV5DjUVrhAFov2s+4lgPx+qjE=";
  patches = [ ];
  buildInputs = old.buildInputs ++ [ aws-lc ];
})
