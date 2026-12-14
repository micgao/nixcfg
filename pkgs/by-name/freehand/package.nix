{
  lib,
  python312Packages,
  fetchFromGitHub,
}:

let
  # Built from the GitHub tag, not PyPI (freehand-ai lags); upstream's install.sh
  # targets Python 3.12, so this packages that pairing.
  version = "0.1.5";
  rev = "50ffa8842478ff61982d1b2b543fe8486412566c"; # tag v0.1.5
  hash = "sha256-dmyw5A4gMvWS39Z15o/U+H92z6XePCk11onMnrd+0hg=";

  # Anthropic SDK at the version upstream's uv.lock pins, not nixpkgs' 2.x:
  # Freehand pins anthropic>=1.13,<2 because SDK 2.x changed API-key
  # authentication, breaking Anthropic-compatible endpoints that still expect
  # x-api-key.
  anthropicVersion = "1.13.0";
  anthropicHash = "sha256-slAzRfL6v31R59mCo3ta4Gixws0aIyykE0LJgQ96vws=";

  anthropic-1 = python312Packages.buildPythonPackage {
    pname = "anthropic";
    version = anthropicVersion;
    pyproject = true;

    src = fetchFromGitHub {
      owner = "anthropics";
      repo = "anthropic-sdk-python";
      tag = "v${anthropicVersion}";
      hash = anthropicHash;
    };

    # The upstream pin is exact (hatchling==); nix builds without isolation.
    postPatch = ''
      substituteInPlace pyproject.toml --replace-fail 'hatchling==' 'hatchling>='
    '';

    build-system = [
      python312Packages.hatchling
      python312Packages.hatch-fancy-pypi-readme
    ];

    dependencies = with python312Packages; [
      anyio
      docstring-parser
      httpx2
      jiter
      pydantic
      sniffio
      typing-extensions
    ];

    doCheck = false; # the SDK test suite needs network access
    pythonImportsCheck = [ "anthropic" ];
  };
in
python312Packages.buildPythonApplication {
  pname = "freehand";
  inherit version;
  pyproject = true;

  src = fetchFromGitHub {
    owner = "microsoft";
    repo = "FreeHand";
    rev = rev;
    inherit hash;
  };

  build-system = [ python312Packages.setuptools ];

  dependencies = [
    python312Packages.prompt-toolkit
    python312Packages.rich
    python312Packages.pillow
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
