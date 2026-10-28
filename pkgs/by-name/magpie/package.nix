{
  lib,
  buildGoModule,
  fetchFromGitHub,
  pkg-config,
  copyDesktopItems,
  makeDesktopItem,
  wrapGAppsHook3,
  glib,
  glib-networking,
  gtk3,
  webkitgtk_4_1,
  wayland,
  fontconfig,
  libx11,
  withGui ? false,
}:

let
  version = "0.1.1825";
  rev = "5160809d2e1dae3cf4972419d6c00f8628917f61"; # tag v0.1.1825
in
buildGoModule {
  pname = "magpie" + lib.optionalString (!withGui) "-cli";
  inherit version;

  src = fetchFromGitHub {
    owner = "yetone";
    repo = "magpie";
    rev = rev;
    hash = "sha256-BPa87e2eBSGu9Fqkj5SV+PE5/cdMKj2PG5roGAQFudc=";
  };

  vendorHash = "sha256-TnyCe6gD8SC4625Fc5iFSDLbs0a0ehdi0MlN1kANoQg=";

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

  nativeBuildInputs = lib.optionals withGui [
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
