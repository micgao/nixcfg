{
  lib,
  python3Packages,
  fetchFromGitHub,
}:

let
  version = "0.1.5";
  rev = "50ffa8842478ff61982d1b2b543fe8486412566c"; # tag v0.1.5
  hash = "sha256-dmyw5A4gMvWS39Z15o/U+H92z6XePCk11onMnrd+0hg=";

  anthropicVersion = "1.13.0";
  anthropicHash = "sha256-slAzRfL6v31R59mCo3ta4Gixws0aIyykE0LJgQ96vws=";

  anthropic-1 = python3Packages.anthropic.overridePythonAttrs (_: {
    version = anthropicVersion;
    src = fetchFromGitHub {
      owner = "anthropics";
      repo = "anthropic-sdk-python";
      tag = "v${anthropicVersion}";
      hash = anthropicHash;
    };

    postPatch = ''
      substituteInPlace pyproject.toml --replace-fail 'hatchling==' 'hatchling>='
    '';

    dependencies = with python3Packages; [
      anyio
      docstring-parser
      httpx2
      jiter
      pydantic
      sniffio
      typing-extensions
    ];

    doCheck = false; # the SDK's tests need network access
    nativeCheckInputs = [ ]; # and drop 2.x's test-only inputs
    pythonImportsCheck = [ "anthropic" ];
  });
in
python3Packages.buildPythonApplication {
  pname = "freehand";
  inherit version;
  pyproject = true;

  src = fetchFromGitHub {
    owner = "microsoft";
    repo = "FreeHand";
    rev = rev;
    inherit hash;
  };

  build-system = [ python3Packages.setuptools ];

  dependencies = [
    python3Packages.prompt-toolkit
    python3Packages.rich
    anthropic-1
  ];

  pythonImportsCheck = [ "freehand" ];

  meta = {
    description = "An agent harness that leaves the decisions to the model";
    homepage = "https://github.com/microsoft/FreeHand";
    license = lib.licenses.mit;
    mainProgram = "freehand";
    platforms = lib.platforms.unix;
  };
}
