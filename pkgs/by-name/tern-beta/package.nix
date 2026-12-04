# Tern (Stencil Labs) is a closed-beta product. There is no public
# source or download URL -- builds live behind a sign-in at
# build.stencil.so -- so the tarball is supplied by hand:
#
#   1. Download Tern-<version>-linux-x86_64.tar.gz from the beta.
#   2. nix-store --add-fixed sha256 Tern-<version>-linux-x86_64.tar.gz
#   3. Set `version` and `hash` below to match, then build.
#
# Adapted from the community packagings (PlumJam, Theo Paris), with
# the login-shell probe shim written to the glue law.
{
  lib,
  stdenv,
  requireFile,
  makeWrapper,
  patchelf,
  binutils,
  writers,
  bashInteractive,
  nushell,
  vulkan-loader,
  libglvnd,
  wayland,
  libxkbcommon,
  libxcb,
  glib,
  glib-networking,
  gsettings-desktop-schemas,
  gtk3,
  webkitgtk_4_1,
  libwpe,
  libwpe-fdo,
  pipewire,
  pam,
  libpulseaudio,
  zenity,
  perf,
  gst_all_1,
  writeText,
}:

let
  version = "0.9.42";

  # DT_NEEDED holds only libc/libm/libdl/libpthread/librt/libutil/
  # libgcc_s plus libstdc++; everything else is dlopen()'d at
  # runtime, so autoPatchelf would miss it entirely. This set comes
  # from `strings` on the binary: wgpu's Vulkan + EGL/GLES chain,
  # the Wayland and X11 windows, the WebKitGTK / WPE bindings for
  # the browser block, and libpipewire for screen sharing.
  runtimeLibs = [
    stdenv.cc.cc.lib
    vulkan-loader
    libglvnd
    wayland
    libxkbcommon
    libxcb
    glib
    gtk3
    webkitgtk_4_1
    libwpe
    libwpe-fdo
    pipewire
    # New in 0.9.42's dlopen set: libpam (auth) and
    # libpulse-simple (audio).
    pam
    libpulseaudio
  ];

  runtimeLibraryPath = lib.makeLibraryPath runtimeLibs;

  # Programs tern runs at runtime; PATH, not rpath:
  #   zenity - file/save/confirmation dialogs
  #   glib   - gdbus, for the settings portal (glib.bin; plain
  #            `glib` has no bin/)
  #   perf   - drives the `perf since` marks
  runtimePrograms = [
    zenity
    glib.bin
    perf
  ];

  # The login-probe shim (see tern-login-probe.py). Installed as
  # bin/nu so $SHELL keeps the file name of a real shell and Tern's
  # shell detection sees the shell it configured.
  loginShell = writers.writePython3Bin "nu" {
    makeWrapperArgs = [
      "--set"
      "TERN_PROBE_BASH"
      (lib.getExe bashInteractive)
      "--set"
      "TERN_PROBE_NU"
      (lib.getExe nushell)
    ];
  } ./tern-login-probe.py;

  tests = writers.writePython3Bin "tern-login-probe-tests" { } ./test_tern-login-probe.py;

  # Tern's Rust fontconfig parser fails on NixOS's fonts.conf and
  # falls back to its known FHS font dirs (/usr/share/fonts,
  # /usr/local/share/fonts, ~/.fonts), none of which hold NixOS
  # fonts -- it ends up rendering with its own bundled fonts
  # instead of the desktop's. Point FONTCONFIG_FILE at a minimal
  # config naming the real font dirs, plus the system conf.d so
  # the desktop's rendering settings (hinting, antialiasing) apply.
  fontsConf = writeText "tern-fonts.conf" ''
    <?xml version="1.0"?>
    <!DOCTYPE fontconfig SYSTEM "fonts.dtd">
    <fontconfig>
      <dir>/run/current-system/sw/share/fonts</dir>
      <dir>/nix/var/nix/profiles/default/share/fonts</dir>
      <dir prefix="xdg">fonts</dir>
      <dir>~/.fonts</dir>
      <include ignore_missing="yes">/etc/fonts/conf.d</include>
      <cachedir prefix="xdg_cache">fontconfig</cachedir>
    </fontconfig>
  '';
in
stdenv.mkDerivation {
  pname = "tern-beta";
  inherit version;

  src = requireFile {
    name = "Tern-${version}-linux-x86_64.tar.gz";
    # Placeholder: replace with the real hash once the tarball is
    # added to the store (see the header comment).
    hash = "sha256-VE5e7/bQyTxytKjOh/PurY5iCr3UY6ZvFdHpO/v9UNw=";
    message = ''
      Tern is a closed beta with no public download. Sign in at
      https://build.stencil.so, download
      Tern-${version}-linux-x86_64.tar.gz, then run:

        nix-store --add-fixed sha256 Tern-${version}-linux-x86_64.tar.gz

      and set the real hash in pkgs/by-name/tern-beta/package.nix.
    '';
  };

  nativeBuildInputs = [
    makeWrapper
    patchelf
    binutils
  ];

  dontConfigure = true;
  dontBuild = true;
  # dontPatchELF keeps the generic fixupPhase from rewriting the
  # RPATH set below; autoPatchelf has no work to do, because
  # everything outside libc/libstdc++ is dlopen()'d at runtime.
  dontPatchELF = true;

  installPhase = ''
    runHook preInstall

    # unpackPhase sets sourceRoot=tern; cwd is the tarball's tern/
    # directory and the only file in it is ./tern.
    appDir="$out/opt/tern"
    mkdir -p "$appDir" "$out/bin"
    cp -a . "$appDir/"
    chmod -R u+w "$appDir"

    # Before the wrapper, so strip sees a real file.
    strip --strip-unneeded "$appDir/tern" || true

    patchelf --set-interpreter "${stdenv.cc.bintools.dynamicLinker}" "$appDir/tern"
    patchelf --set-rpath "${runtimeLibraryPath}:$ORIGIN/../lib:$ORIGIN" "$appDir/tern"

    # The wrapper supplies the dlopen()'d libraries, the runtime
    # programs, and the WebKit environment:
    #   GIO_EXTRA_MODULES - WebKitGTK's TLS backend is a GIO module
    #     that libsoup dlopens via glib-networking; without it the
    #     browser block cannot make https requests.
    #   XDG_DATA_DIRS - tern reads the org.gnome.desktop.interface
    #     schema itself; without the desktop schemas on the path the
    #     read fails and settings fall back to tern's own defaults.
    #   GST_PLUGIN_SYSTEM_PATH_1_0 - WebKitGTK plays media through
    #     gstreamer; without the plugin path it finds no decoder.
    # SHELL is the login shell the environment probe spawns; the
    # shim keeps that probe on bash while everything else stays on
    # nushell. The shim directory also leads PATH, because Tern
    # resolves its configured shell ("nu", a name in its registry,
    # not a path) by lookup: the shim must win that lookup so the
    # probe reaches it, while pane launches pass through to the
    # real nushell.
    makeWrapper "$appDir/tern" "$out/bin/tern" \
      --prefix LD_LIBRARY_PATH : "${runtimeLibraryPath}" \
      --prefix PATH : "${loginShell}/bin" \
      --prefix PATH : "${lib.makeBinPath runtimePrograms}" \
      --set SHELL "${loginShell}/bin/nu" \
      --set FONTCONFIG_FILE "${fontsConf}" \
      --prefix GIO_EXTRA_MODULES : "${glib-networking}/lib/gio/modules" \
      --prefix XDG_DATA_DIRS : "${gsettings-desktop-schemas}/share/gsettings-schemas/${gsettings-desktop-schemas.name}" \
      --prefix GST_PLUGIN_SYSTEM_PATH_1_0 : "${lib.getLib gst_all_1.gst-plugins-base}/lib/gstreamer-1.0"

    runHook postInstall
  '';

  passthru = {
    inherit loginShell;
    tests.login-probe = tests;
  };

  meta = {
    description = "Stencil's Rust-native terminal workspace: daemon-backed sessions, native blocks for shells, agents, files and browsers";
    homepage = "https://stencil.so/tern";
    license = lib.licenses.unfree;
    mainProgram = "tern";
    platforms = [ "x86_64-linux" ];
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
