{
  lib,
  buildGoModule,
  fetchFromGitHub,
  pkg-config,
  copyDesktopItems,
  makeDesktopItem,
  makeWrapper,
  wrapGAppsHook3,
  glib,
  glib-networking,
  gtk3,
  bun,
  webkitgtk_4_1,
  wayland,
  fontconfig,
  libx11,
  withGui ? false,
}:

let
  version = "0.1.2873";
  rev = "7aff42d8632f1f530ba610058d06c4f0ba7399f3"; # tag v0.1.2873
in
buildGoModule {
  pname = "magpie" + lib.optionalString (!withGui) "-cli";
  inherit version;

  src = fetchFromGitHub {
    owner = "yetone";
    repo = "magpie";
    rev = rev;
    hash = "sha256-J1ga3mZLa0uGOBx4Wc0wCxEotCfr5kBW4+GnFB/9cz4=";
  };

  vendorHash = "sha256-tYSKQMQa3cdhED4Yss/Frxd5midK6o2WND7/fRUtSuc=";

  subPackages = [ "." ];

  tags =
    if withGui then
      [
        "production"
        "gtk3"
      ]
    else
      [ "nogui" ];

  env.CGO_ENABLED = if withGui then 1 else 0;

  ldflags = [
    "-s"
    "-w"
    "-X"
    "main.version=${version}-0-g${lib.substring 0 7 rev}"
  ];

  nativeBuildInputs = [
    makeWrapper
  ] 
  ++ lib.optionals withGui [
    pkg-config
    wrapGAppsHook3
    copyDesktopItems
  ];

  buildInputs = lib.optionals withGui [
    glib
    glib-networking
    gtk3
    webkitgtk_4_1
    wayland
    fontconfig
    libx11
  ];

  preFixup = ''
    wrapProgram "$out/bin/magpie" --set MAGPIE_BUN ${lib.getExe bun}
  '';

  desktopItems = lib.optionals withGui [
    (makeDesktopItem {
      name = "magpie";
      desktopName = "magpie";
      comment = "Every agent's model. One place.";
      exec = "magpie %u";
      icon = "magpie";
      startupWMClass = "magpie";
      categories = [
        "Development"
        "Utility"
      ];
      mimeTypes = [ "x-scheme-handler/magpie" ];
      terminal = false;
    })
  ];

  postInstall = lib.optionalString withGui ''
    install -Dm644 internal/gui/icon-256.png \
      $out/share/icons/hicolor/256x256/apps/magpie.png
  '';
  doCheck = false;

  meta = {
    description = "Local gateway that points any agent at any model";
    homepage = "https://github.com/yetone/magpie";
    license = lib.licenses.mit;
    mainProgram = "magpie";
    platforms = if withGui then lib.platforms.linux else lib.platforms.unix;
    longDescription = ''
      Magpie is a local gateway (127.0.0.1:3425 by default) that speaks the
      OpenAI, Anthropic and Gemini protocols, so Claude Code, Codex, Gemini
      CLI and the rest can be pointed at whatever provider you have.

      ${
        if withGui then
          "This is the desktop build: a window and a menu-bar icon."
        else
          ''
            This is the terminal build (`-tags nogui`): TUI, CLI and
            `magpie serve`. It does not open a window. On a machine without
            a display, run `magpie web` or `magpie serve`.
          ''
      }
    '';
  };
}
