{
  lib,
  stdenv,
  fetchFromGitHub,
  pkg-config,
  cairo,
  fontconfig,
  glib,
  libGL,
  libdrm,
  libepoxy,
  gtk3,
  libX11,
  libdecor,
  libxkbcommon,
  libxcb,
  wayland,
  wayland-protocols,
  wayland-scanner,
  xcbutilimage,
  xcbutilkeysyms,
  xcbutilrenderutil,
  xcbutilwm,
  xwayland,
}:

let
  rev = "8c42008a923f3d3de8a28ead08fa29620b33fe42";
in
stdenv.mkDerivation (finalAttrs: {
  pname = "swell-wayland";
  version = "unstable-${lib.substring 0 7 rev}";

  src = fetchFromGitHub {
    owner = "justinfrankel";
    repo = "WDL";
    inherit rev;
    hash = "sha256-ey5U6GlUsxrWAVv8dbLYrDxmG5gt3/ZS/AH1ni/3avs=";
  };

  postPatch = ''
    substituteInPlace WDL/swell/swell-xwayland-bridge.cpp \
      --replace-fail '"Xwayland", server_name' '"${xwayland}/bin/Xwayland", server_name'
  '';

  nativeBuildInputs = [
    pkg-config
    wayland-scanner
  ];

  buildInputs = [
    cairo
    fontconfig
    glib
    libGL
    libdrm
    libepoxy
    libxcb
    libX11
    libdecor
    libxkbcommon
    gtk3
    wayland
    wayland-protocols
    xcbutilimage
    xcbutilkeysyms
    xcbutilrenderutil
    xcbutilwm
  ];

  makeFlags = [
    "-C"
    "WDL/swell"
    "WAYLAND=1"
  ];

  installPhase = ''
    runHook preInstall
    mkdir -p $out/lib
    cp WDL/swell/libSwell.so $out/lib/
    runHook postInstall
  '';

  meta = {
    description = "Experimental native-Wayland SWELL library for REAPER (WDL PR #40)";
    homepage = "https://github.com/justinfrankel/WDL";
    changelog = "https://github.com/justinfrankel/WDL/pull/40";
    license = lib.licenses.zlib;
    platforms = lib.platforms.linux;
    maintainers = [ ];
  };
})
