{
  description = "PrintableBinary values for strict JSON";
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/331800de5053fcebacf6813adb5db9c9dca22a0c";
    yyjson = {
      url = "github:pmarreck/yyjsonz/aee173613a1575b23e8a541f09a68b1387ad45f3";
      flake = false;
    };
    printable-binary = {
      url = "github:pmarreck/printable-binary/2a876f2300b9dfe9e08f478835b62c9db3db738f";
      flake = false;
    };
  };
  outputs = { self, nixpkgs, yyjson, printable-binary }:
    let
      each = nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
    in {
      packages = each (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          native = assert pkgs.zig.version == "0.16.0"; pkgs.stdenvNoCC.mkDerivation {
            name = "pb-json-native";
            src = pkgs.lib.fileset.toSource {
              root = ./.;
              fileset = pkgs.lib.fileset.unions [ ./build.zig ./build.zig.zon ./tests/consumer.c ./tests/consumer.zig ];
            };
            nativeBuildInputs = [ pkgs.zig ];
            dontConfigure = true;
            buildPhase = ''
              mkdir deps
              ln -s ${yyjson} deps/yyjson
              export ZIG_GLOBAL_CACHE_DIR="$TMPDIR/global"
              export ZIG_LOCAL_CACHE_DIR="$TMPDIR/local"
              jobs=()
              if (( NIX_BUILD_CORES > 0 )); then jobs=(-j"$NIX_BUILD_CORES"); fi
              zig build "''${jobs[@]}" --system deps -Doptimize=ReleaseSafe --prefix "$out"
            '';
            dontInstall = true;
          };
        in { inherit native; default = native; luajit = pkgs.luajit; });
      checks = each (system: {
        suite = nixpkgs.legacyPackages.${system}.runCommand "pb-json-check" {} ''
          ${self.packages.${system}.native}/bin/test-consumer
          touch "$out"
        '';
      });
    };
}
