{
  lib,
  python3Packages,
  fetchFromGitHub,
  libopus,
}:

python3Packages.buildPythonApplication rec {
  pname = "musegadget";
  # Upstream has no releases; this is the Linux client at the pinned
  # main-branch commit below. Run ./update.sh to bump it.
  version = "0.1.0-unstable-2026-11-18";

  pyproject = true;

  src = fetchFromGitHub {
    owner = "facebookincubator";
    repo = "muse-gadget-sdk";
    rev = "6a44074014daad1a623f54e62a169f514741836b";
    hash = "sha256-0WtlC3LWyO1/1cIkC2vEyPLSDkJtBRZ5qSbbgf88A6w=";
  };

  # Only the Linux client is built; the rest of the repo is ESP32 firmware.
  sourceRoot = "${src.name}/linux";

  build-system = [ python3Packages.setuptools ];

  # pyproject.toml lists only cryptography and websockets. dbus and gi have
  # no wheels, so upstream takes them from the distro on Debian; here they
  # are the Nix Python packages. sounddevice is upstream's optional
  # `voice` extra, included so `voice-call --live` works without a second
  # package.
  dependencies = with python3Packages; [
    cryptography
    websockets
    dbus-python
    pygobject3
    sounddevice
  ];

  # Video calls load the system Opus library with ctypes
  # (apt: libopus0). It is not a Python dependency, so it is wired in
  # explicitly below.
  buildInputs = [ libopus ];

  makeWrapperArgs = [
    "--prefix"
    "LD_LIBRARY_PATH"
    ":"
    (lib.makeLibraryPath [ libopus ])
  ];

  nativeCheckInputs = with python3Packages; [
    pytest
  ];

  # Upstream's tests are hardware-free (see linux/AGENTS.md). Opus is only
  # needed at runtime for the video-call tests; the rest skip without it.
  preCheck = ''
    export LD_LIBRARY_PATH=${lib.makeLibraryPath [ libopus ]}:$LD_LIBRARY_PATH
  '';

  passthru.updateScript = ./update.sh;

  meta = {
    description = "Make a Linux computer into a Muse gadget (Linux Device SDK)";
    homepage = "https://gadgets.muse.ai";
    license = lib.licenses.asl20;
    platforms = [ "x86_64-linux" ];
    mainProgram = "musegadget";
  };
}
