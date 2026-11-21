# libSwell with native Wayland support, built from Cockos' WDL.
#
# REAPER draws its own widgets through SWELL rather than GTK/Qt, and on Linux it
# loads libSwell.so from its own install directory. This package builds that
# library from WDL's Wayland work so REAPER can run natively on Wayland while
# still hosting X11 plugin windows through its Xwayland bridge.
#
# Source: justinfrankel/WDL PR #40, "Wayland support and Linux fixes"
#   https://github.com/justinfrankel/WDL/pull/40
# Pinned by merge commit, NOT the moving `pull/40/merge` ref, so builds are
# reproducible and updating is deliberate:
#   rev  8c42008 — PR #40 merged onto WDL master 6a67ec5, taken 2026-11-19
# The PR was still OPEN at that date; re-read it before bumping.
#
# Refresh procedure: read the PR's current merge SHA, bump `rev` and the hash
# (`nix-prefetch-url --unpack https://github.com/justinfrankel/WDL/archive/<rev>.tar.gz`),
# then build and check `objdump -p .../libSwell.so | grep NEEDED` still lists
# libwayland-client and libdecor.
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

  # The bridge launches Xwayland itself; point it at the store copy rather than
  # whatever happens to be on PATH at runtime.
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

  # Dark native menus, dialogs and controls for REAPER. Copy to
  # ~/.config/REAPER/libSwell-user.colortheme; SWELL reads it once at startup.
  passthru.colorTheme = ./libSwell-user.colortheme;

  meta = {
    description = "Experimental native-Wayland SWELL library for REAPER (WDL PR #40)";
    homepage = "https://github.com/justinfrankel/WDL";
    changelog = "https://github.com/justinfrankel/WDL/pull/40";
    license = lib.licenses.zlib;
    platforms = lib.platforms.linux;
    maintainers = [ ];
  };
})
