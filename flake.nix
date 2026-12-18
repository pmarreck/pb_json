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
      each = nixpkgs.lib.genAttrs (builtins.attrNames platform);
      platform = {
        x86_64-linux = "linux-amd64";
        aarch64-linux = "linux-arm64";
        x86_64-darwin = "macos-amd64";
        aarch64-darwin = "macos-arm64";
      };
      revision = if self ? rev && self ? revCount
        then "r${toString self.revCount}-${builtins.substring 0 6 self.rev}"
        else if self ? dirtyRev then "dirty" else "revision-unavailable";
    in {
      packages = each (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          native = assert pkgs.zig.version == "0.16.0"; pkgs.stdenvNoCC.mkDerivation {
            name = "pb-json-native";
            src = pkgs.lib.fileset.toSource {
              root = ./.;
              fileset = pkgs.lib.fileset.unions [ ./build.zig ./build.zig.zon ./src ./tests/consumer.c ./tests/consumer.zig ];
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
          values = pkgs.runCommand "pb-json-values" {} ''
            mkdir -p "$out/lua"
            cp ${./lua/pb_json_value.lua} "$out/lua/pb_json_value.lua"
            cp ${printable-binary}/lua/{printable_binary,pb_textual}.lua "$out/lua/"
            cp ${printable-binary}/{character_map.txt,LICENSE} "$out/"
            # The tags don't carry a map ID. Never select a map from the environment.
            substituteInPlace "$out/lua/printable_binary.lua" \
              --replace-fail 'os.getenv("PRINTABLE_BINARY_MAP")' 'nil'
          '';
          library = pkgs.runCommand "pb-json-library" {} ''
            mkdir -p "$out/lua"
            ln -s ${values}/lua/*.lua "$out/lua/"
            ln -s ${values}/character_map.txt "$out/"
            cp ${./lua/pb_json.lua} "$out/lua/pb_json.lua"
            cp ${yyjson}/LICENSE "$out/LICENSE.yyjson"
            ln -s ${values}/LICENSE "$out/LICENSE.printable-binary"
            cat > "$out/lua/pb_json_native.lua" <<'LUA'
            local ffi = require("ffi")
            ffi.cdef[=[
            ${builtins.readFile ./src/adapter.h}
            ]=]
            return ffi.load("${native}/lib/libpb_json${pkgs.stdenv.hostPlatform.extensions.sharedLibrary}")
            LUA
          '';
          main = pkgs.writeText "pb-json.lua" ''
            package.path = "${library}/lua/?.lua"
            local about = "pb-json 0.1.0 ${revision} | PrintableBinary JSON values | PF=${platform.${system}}${pkgs.lib.optionalString pkgs.stdenv.isLinux " VARIANT=gnu"}"
            ${builtins.readFile ./lua/cli.lua}
          '';
          cli = pkgs.runCommand "pb-json-0.1.0" { meta.mainProgram = "pb-json"; } ''
            mkdir -p "$out/bin"
            cat > "$out/bin/pb-json" <<'SCRIPT'
            #!${pkgs.runtimeShell}
            exec ${pkgs.luajit}/bin/luajit -E ${main} "$@"
            SCRIPT
            chmod +x "$out/bin/pb-json"
            echo '${builtins.toJSON { inherit revision; commit = self.rev or null; }}' > "$out/provenance.json"
          '';
        in {
          inherit native values library;
          default = cli;
          luajit = pkgs.luajit;
          growth = pkgs.writeShellScriptBin "pb-json-growth" ''
            export LUA_PATH="${library}/lua/?.lua"
            exec ${pkgs.luajit}/bin/luajit ${./tests/growth.lua}
          '';
          suite = self.checks.${system}.suite;
        });
      checks = each (system: let p = self.packages.${system}; in {
        suite = nixpkgs.legacyPackages.${system}.runCommand "pb-json-check" {} ''
          ${p.native}/bin/test-consumer
          export LUA_PATH="${p.values}/lua/?.lua"
          ${p.luajit}/bin/luajit ${./tests/value.lua}
          export LUA_PATH="${p.library}/lua/?.lua"
          ${p.luajit}/bin/luajit ${./tests/document.lua}
          ${p.growth}/bin/pb-json-growth
          bash ${./tests/cli} ${p.default}/bin/pb-json ${./examples} ${platform.${system}}
          touch "$out"
        '';
      });
    };
}
