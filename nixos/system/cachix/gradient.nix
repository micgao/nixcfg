{ ... }: {

  nix.settings = {
    extra-substituters = [ "https://public.gradient.ci/cache/micgao" ];
    extra-trusted-public-keys = [
      "public.gradient.ci-micgao:n3JtEgaedoes3Y3jE5Dxl2vuEePdLoptJEnO85iohnI="
    ];
  };

}
