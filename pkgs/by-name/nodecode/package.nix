{
  lib,
  stdenv,
  fetchurl,
  makeWrapper,
  patchelf,
  python3,
  writers,
  cacert,
  bash,
  gitMinimal,
  openssl,
  sqlite,
  versionCheckHook,
}:

let
  version = "0.1.23";
  # Asset names carry the commit a release was built from:
  # nodecode-<rev>-<platform>.tar.gz. update.nu rewrites it with the version.
  rev = "4512b74b2";
in
stdenv.mkDerivation {
  pname = "nodecode";
  inherit version;

  src = fetchurl {
    url = "https://github.com/nodecode-ai/nodecode/releases/download/v${version}/nodecode-${rev}-x86_64-linux.tar.gz";
    hash = "sha256-aHd9wz6BE1Ov3GZ/18D+ldNnhwRDfbd2NttZQDdyDqA=";
  };

  nativeBuildInputs = [
    makeWrapper
    patchelf
    python3
  ];

  # Catch a trailer repair (below) that broke startup.
  nativeInstallCheckInputs = [ versionCheckHook ];
  doInstallCheck = true;

  dontConfigure = true;
  dontBuild = true;

  installPhase = ''
    runHook preInstall

    # Kept for fix-sbcl-core.py in postFixup: the pristine binary, whose
    # trailer offsets are the truth the patched one is repaired against.
    pristine=$PWD/nodecode

    # The release tree moves whole: the SBCL image resolves argv[0]'s
    # symlinks and reads its own definitions from src/ beside the binary,
    # so the tree stays together; it stays out of $out/bin because stdenv's
    # strip (which walks bin) corrupts this ELF's dynamic symbols.
    mkdir -p $out/share/nodecode
    cp -a . $out/share/nodecode/

    # Nix stamps every store file with mtime 1 (1970), older than the load
    # time the image records for its own system, so ASDF judges the release's
    # precompiled cell fasls (src/fasl/) stale and recompiles them into the
    # read-only store. Without them the cells compile once into the user's
    # writable ASDF cache.
    rm -rf $out/share/nodecode/src/fasl

    # A wrapper rather than a symlink, so bash and git are reachable where
    # PATH is minimal (the shell tool runs bash; the organism commits its
    # layers and checkpoints with git) and the CA bundle travels with the
    # package. --set-default: a caller's SSL_CERT_FILE wins.
    makeWrapper $out/share/nodecode/nodecode $out/bin/nodecode \
      --prefix PATH : ${
        lib.makeBinPath [
          bash
          gitMinimal
        ]
      } \
      --set-default SSL_CERT_FILE ${cacert}/etc/ssl/certs/ca-bundle.crt

    runHook postInstall
  '';

  postFixup = ''
    bin=$out/share/nodecode/nodecode

    # patchelf by hand, not autoPatchelfHook: growing the ELF moves the SBCL
    # image appended after the runtime, and fix-sbcl-core.py has to repair
    # its trailer after the last growth. autoPatchelfHook runs from
    # postFixupHooks, after this hook, past the repair.
    patchelf --set-interpreter "$(cat "$NIX_BINTOOLS/nix-support/dynamic-linker")" "$bin"
    # dlopen'd by soname at startup (libssl.so.3, libcrypto.so.3,
    # libsqlite3.so.0): no DT_NEEDED entries, so they ride on RUNPATH.
    patchelf --add-rpath ${
      lib.makeLibraryPath [
        (lib.getLib openssl)
        (lib.getLib sqlite)
      ]
    } "$bin"
    python3 ${./fix-sbcl-core.py} "$pristine" "$bin"
  '';

  passthru = {
    updateScript = ./update.nu;
    tests.core = writers.writePython3Bin "nodecode-core-tests" {
      makeWrapperArgs = [ "--set SBCL_CORE_FIXER ${./fix-sbcl-core.py}" ];
    } ./test_fix-sbcl-core.py;
  };

  meta = {
    description = "A living agent organism in Lisp";
    longDescription = ''
      Nodecode is an agent that rewrites itself. It runs as one process in
      SBCL, shells attach to it, and the model's single tool evaluates Lisp
      in the running program, keeping what it defines. State lives under
      ~/.nodecode. Run from the store the build never updates itself:
      bump it with update.nu instead of `nodecode update`.
    '';
    homepage = "https://nodecode.ai";
    license = lib.licenses.mit;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    platforms = [ "x86_64-linux" ]; # upstream ships no aarch64-linux build
    mainProgram = "nodecode";
  };
}
