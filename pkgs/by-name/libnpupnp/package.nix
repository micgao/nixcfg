{
  lib,
  stdenv,
  fetchurl,
  meson,
  ninja,
  pkg-config,
  curl,
  libmicrohttpd,
}:

stdenv.mkDerivation (finalAttrs: {
  pname = "libnpupnp";
  version = "6.3.0";

  # OpenWrt's mirror first: upstream lesbonscomptes.com hangs when it's down.
  src = fetchurl {
    urls = [
      "https://sources.openwrt.org/libnpupnp-${finalAttrs.version}.tar.gz"
      "https://www.lesbonscomptes.com/upmpdcli/downloads/libnpupnp-${finalAttrs.version}.tar.gz"
    ];
    hash = "sha256-CC2ZkXgpHtRa4kw/2eeBEg0+yU1h0REh5brJDGk2XNo=";
  };

  nativeBuildInputs = [
    meson
    ninja
    pkg-config
  ];

  buildInputs = [
    curl
    libmicrohttpd
  ];

  meta = {
    description = "C++ UPnP library derived from libupnp, used by upmpdcli";
    homepage = "https://framagit.org/medoc92/npupnp";
    license = lib.licenses.bsd3;
    platforms = lib.platforms.linux;
  };
})
