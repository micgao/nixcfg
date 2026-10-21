{
  lib,
  stdenv,
  fetchurl,
  meson,
  ninja,
  pkg-config,
  curl,
  libnpupnp,
}:

stdenv.mkDerivation (finalAttrs: {
  pname = "libupnpp";
  version = "1.0.4";

  src = fetchurl {
    urls = [
      "https://www.lesbonscomptes.com/upmpdcli/downloads/libupnpp-${finalAttrs.version}.tar.gz"
      "https://sources.openwrt.org/libupnpp-${finalAttrs.version}.tar.gz"
    ];
    hash = "sha256-Rzihm+UcCb1Zomso4wUXLiBSwOlwsvrZIyCi188RV8U=";
  };

  nativeBuildInputs = [
    meson
    ninja
    pkg-config
  ];

  buildInputs = [ curl ];

  # libupnpp.pc lists libnpupnp in Requires.
  propagatedBuildInputs = [ libnpupnp ];

  meta = {
    description = "C++ wrapper over libnpupnp for UPnP devices and control points";
    homepage = "https://framagit.org/medoc92/libupnpp";
    license = lib.licenses.lgpl21Plus;
    platforms = lib.platforms.linux;
  };
})
