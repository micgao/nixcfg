{
  lib,
  stdenv,
  fetchurl,
  meson,
  ninja,
  pkg-config,
  curl,
  jsoncpp,
  libmicrohttpd,
  libmpdclient,
  libupnpp,
  python3,
}:

stdenv.mkDerivation (finalAttrs: {
  pname = "upmpdcli";
  version = "1.9.17";

  src = fetchurl {
    urls = [
      "https://www.lesbonscomptes.com/upmpdcli/downloads/upmpdcli-${finalAttrs.version}.tar.gz"
      "https://sources.openwrt.org/upmpdcli-${finalAttrs.version}.tar.gz"
    ];
    hash = "sha256-Xrm6L00nkOMC/BeIUJeJgEu4ZhYeTZrgXhO8b3X8Th8=";
  };

  # The sample config is installed to /etc and copied over by a script;
  # it stays in share/upmpdcli, and the service passes its own config.
  postPatch = ''
    substituteInPlace meson.build \
      --replace-fail "install_data('src/upmpdcli.conf-dist', install_dir: '/etc')" "" \
      --replace-fail "meson.add_install_script('tools/installconfig.sh')" ""
  '';

  nativeBuildInputs = [
    meson
    ninja
    pkg-config
  ];

  buildInputs = [
    curl
    jsoncpp
    libmicrohttpd
    libmpdclient
    libupnpp
    # Shebang of the radio and media server helper scripts.
    (python3.withPackages (ps: [ ps.requests ]))
  ];

  meta = {
    description = "UPnP AV and OpenHome media renderer front-end for MPD";
    homepage = "https://framagit.org/medoc92/upmpdcli";
    license = lib.licenses.lgpl21Plus;
    platforms = lib.platforms.linux;
    mainProgram = "upmpdcli";
  };
})
