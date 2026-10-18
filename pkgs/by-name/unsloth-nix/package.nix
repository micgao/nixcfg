{
  lib,
  stdenv,
  cacert,
  buildFHSEnv,
  nix-update-script,
  fetchurl,
  dpkg,
  glib-networking,
}:

let
  version = "0.1.908-beta";
  hash ="sha256-fKaxiva0JTkcBkcAzuWLuIKcZIIEwHjRXZsXPBYASaY="; 

  unsloth-desktop-unwrapped = stdenv.mkDerivation {
    pname = "unsloth-desktop-unwrapped";
    inherit version hash;

    src = fetchurl {
      url = "https://github.com/unslothai/unsloth/releases/download/v${version}/Unsloth-Desktop-Ubuntu.deb";
      hash = hash;
    };

    nativeBuildInputs = [ dpkg ];

    dontConfigure = true;
    dontBuild = true;
    dontStrip = true;
    dontPatchELF = true;

    installPhase = ''
      runHook preInstall
      dpkg-deb -x $src $out
      runHook postInstall
    '';

    meta = {
      description = "Unsloth Studio desktop payload from the upstream .deb (unwrapped)";
      homepage = "https://unsloth.ai/";
      license = lib.licenses.agpl3Only;
      platforms = [ "x86_64-linux" ];
      sourceProvenance = with lib.sourceTypes; [ binaryNativeCode ];
    };
  };
in
buildFHSEnv {
  pname = "unsloth-desktop";
  inherit version hash;

  includeClosures = true;

  targetPkgs =
    pkgs: with pkgs; [
      webkitgtk_4_1
      gtk3
      libsoup_3
      glib-networking
      gsettings-desktop-schemas
      hicolor-icon-theme
      shared-mime-info
      libayatana-appindicator
      libnghttp2
      nodejs_24
      cacert
      gcc
      pciutils
    ];

  profile = ''
    export SSL_CERT_FILE="${cacert}/etc/ssl/certs/ca-bundle.crt"
    export GIO_EXTRA_MODULES="${glib-networking}/lib/gio/modules:$GIO_EXTRA_MODULES"
    export WEBKIT_DISABLE_DMABUF_RENDERER=1
    export CC=gcc
  '';

  runScript = "${unsloth-desktop-unwrapped}/usr/bin/unsloth-studio";

  extraInstallCommands = ''
    install -Dm644 ${unsloth-desktop-unwrapped}/usr/share/applications/Unsloth.desktop \
      $out/share/applications/unsloth-desktop.desktop
    substituteInPlace $out/share/applications/unsloth-desktop.desktop \
      --replace-fail "Exec=unsloth-studio" "Exec=unsloth-desktop"
    install -Dm644 ${unsloth-desktop-unwrapped}/usr/share/icons/hicolor/128x128/apps/unsloth-studio.png \
      $out/share/icons/hicolor/128x128/apps/unsloth-studio.png
  '';

  passthru.updateScript = ./update.nu;

  meta = {
    description = "Desktop application for running and training AI models locally";
    homepage = "https://unsloth.ai/";
    changelog = "https://github.com/unslothai/unsloth/releases";
    license = lib.licenses.agpl3Only;
    platforms = [ "x86_64-linux" ];
    mainProgram = "unsloth-desktop";
    sourceProvenance = with lib.sourceTypes; [ binaryNativeCode ];
  };
}
