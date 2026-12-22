# The Python the benchmark runs in: `nix build --impure -f scripts/ns-bench/python.nix -o $NS_BENCH/pyenv`.
# pystoi (pure Python, not in nixpkgs) is pip-installed beside it by scripts/ns-bench/run.sh.
let
  pkgs = (builtins.getFlake "nixpkgs").legacyPackages.${builtins.currentSystem};
in
pkgs.python3.withPackages (p: with p; [ numpy scipy soundfile onnxruntime pesq pip ])
