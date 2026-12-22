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
      declarations = path: builtins.concatStringsSep "\n" (builtins.filter
        (line: !(nixpkgs.lib.hasPrefix "#" line) && line != "extern \"C\" {" && line != "}")
        (nixpkgs.lib.splitString "\n" (builtins.readFile path)));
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
          core = wasm: assert pkgs.zig.version == "0.16.0"; pkgs.stdenvNoCC.mkDerivation {
            name = if wasm then "pb-json-wasm-core" else "pb-json-native";
            src = pkgs.lib.fileset.toSource {
              root = ./.;
              fileset = pkgs.lib.fileset.unions [ ./build.zig ./build.zig.zon ./src ./tests/consumer.c ./tests/consumer.zig ];
            };
            nativeBuildInputs = [ pkgs.zig ];
            dontConfigure = true;
            buildPhase = ''
              mkdir deps
              ln -s ${yyjson} deps/yyjson
              ln -s ${printable-binary} deps/printable_binary
              export ZIG_GLOBAL_CACHE_DIR="$TMPDIR/global"
              export ZIG_LOCAL_CACHE_DIR="$TMPDIR/local"
              jobs=()
              if (( NIX_BUILD_CORES > 0 )); then jobs=(-j"$NIX_BUILD_CORES"); fi
              zig build "''${jobs[@]}" --system deps ${if wasm then "-Dtarget=wasm32-wasi -Doptimize=ReleaseSmall" else "-Doptimize=ReleaseSafe"} --prefix "$out"
            '';
            dontInstall = true;
            # Zig records a per-build cache path in each wasm archive member.
            # Repack under stable basenames in the same order, checking bytes.
            preFixup = pkgs.lib.optionalString wasm ''
              for lib in libpb_json.a libyyjson.a; do
                archive="$out/lib/$lib"
                mv "$archive" "$TMPDIR/$lib"
                zig ar t "$TMPDIR/$lib" > members
                objects=()
                while read -r path; do
                  name=$(basename "$path")
                  test ! -e "$name"
                  zig ar p "$TMPDIR/$lib" "$name" > "$name"
                  test -s "$name"
                  objects+=("$name")
                done < members
                zig ar rcsD "$archive" "''${objects[@]}"
                zig ar p "$TMPDIR/$lib" > original
                zig ar p "$archive" | cmp original -
                zig ar t "$archive" | cmp <(printf '%s\n' "''${objects[@]}") -
              done
            '';
          };
          native = core false;
          wasmCore = core true;
          ffiTest = pkgs.runCommand "test-pb-json-ffi" { nativeBuildInputs = [ pkgs.stdenv.cc ]; } ''
            mkdir -p "$out/bin"
            cc -UNDEBUG -Wall -Werror -I${native}/include ${./tests/ffi.c} -L${native}/lib -lpb_json -o "$out/bin/test-ffi"
          '';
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
            ${declarations ./src/adapter.h}
            ${declarations ./src/pb_json.h}
            ]=]
            return ffi.load("${native}/lib/libpb_json${pkgs.stdenv.hostPlatform.extensions.sharedLibrary}")
            LUA
          '';
          # Embed identical Lua source, with platform-specific provenance.
          cliHeader = about: pkgs.writeText "cli.h" ''
            #define PB_ABOUT ${builtins.toJSON about}
            #define PB_SOURCE ${builtins.toJSON (builtins.readFile ./lua/cli.lua)}
          '';
          nativeHeader = cliHeader "pb-json 0.1.0 ${revision} | PrintableBinary JSON values | PF=${platform.${system}}${pkgs.lib.optionalString pkgs.stdenv.isLinux " VARIANT=gnu"}";
          cli = pkgs.runCommand "pb-json-0.1.0" {
            meta.mainProgram = "pb-json";
            nativeBuildInputs = [ pkgs.stdenv.cc pkgs.pkg-config ];
            buildInputs = [ pkgs.luajit ];
          } ''
            mkdir -p "$out/bin"
            ln -s ${nativeHeader} cli.h
            cc -Wall -Werror -O2 -I. -I${native}/include ${./wasm/command.c} \
              -L${native}/lib -lpb_json $(pkg-config --cflags --libs luajit) -o "$out/bin/pb-json"
            echo '${builtins.toJSON { inherit revision; commit = self.rev or null; }}' > "$out/provenance.json"
          '';
          rustSrc = pkgs.lib.fileset.toSource {
            root = ./rust;
            fileset = pkgs.lib.fileset.unions [ ./rust/Cargo.toml ./rust/Cargo.lock ./rust/src ./rust/tests ];
          };
          rust = pkgs.rustPlatform.buildRustPackage {
            pname = "pb-json-rust";
            version = "0.1.0";
            src = rustSrc;
            cargoLock = {
              lockFile = ./rust/Cargo.lock;
              outputHashes = {
                "printable_binary-0.1.0" = "sha256-zpoM6MZQh0n0KUADVbAl/+xzQzb1Feydxhh0owKNwTA=";
              };
            };
            nativeBuildInputs = [ pkgs.clippy pkgs.rustfmt ];
            checkPhase = ''
              runHook preCheck
              if grep -Eq '(^|[^[:alnum:]_])path[[:space:]]*=' Cargo.toml; then
                echo "rust/Cargo.toml must not declare local path dependencies" >&2
                exit 1
              fi
              grep -Fq 'rev = "${printable-binary.rev}"' Cargo.toml
              cargo fmt --check
              cargo clippy --offline --locked --all-targets -- -D warnings
              cargo clippy --offline --locked --no-default-features --all-targets -- -D warnings
              cargo test --offline --locked
              cargo test --offline --locked --no-default-features
              PB_JSON_NATIVE=${cli}/bin/pb-json PB_JSON_EXAMPLES=${./examples} \
                cargo test --offline --locked --test parity
              consumer="$TMPDIR/external-consumer"
              mkdir -p "$consumer/src"
              cp Cargo.lock "$consumer/Cargo.lock"
              cat > "$consumer/Cargo.toml" <<EOF
              [package]
              name = "pb-json-external-consumer"
              version = "0.1.0"
              edition = "2021"

              [dependencies]
              pb_json = { path = "$PWD" }
              EOF
              cat > "$consumer/src/main.rs" <<'EOF'
              use std::collections::BTreeMap;

              fn main() {
                  let pb = pb_json::encode(r#"{"path":"\\\\srv\\logs\\a"}"#).unwrap();
                  assert_eq!(pb, r#"{"path":"⧷⧷srv⧷logs⧷a"}"#);
                  let decoded: BTreeMap<String, String> = pb_json::from_str(&pb).unwrap();
                  assert_eq!(decoded["path"], r"\\srv\logs\a");
                  let extracted = pb_json::extract(&pb, "/path").unwrap();
                  assert_eq!(extracted.as_ascii_str(), Some(r"\\srv\logs\a"));
                  let lines: Vec<BTreeMap<String, String>> =
                      pb_json::from_lines_str(&format!("{pb}\n"))
                          .collect::<Result<_, _>>()
                          .unwrap();
                  assert_eq!(lines, vec![decoded]);
              }
              EOF
              (cd "$consumer" && cargo run --offline)
              runHook postCheck
            '';
            installPhase = ''
              mkdir -p "$out"
              cp -r "$src" "$out/src"
            '';
          };
        in {
          inherit native values library wasmCore ffiTest rust;
          default = cli;
          frontend = import ./web/elm { inherit pkgs; };
          frontendTests = import ./web/elm/checks.nix { inherit pkgs; };
          readme = pkgs.runCommand "pb-json-readme" {} ''
            mkdir -p "$out"
            ${pkgs.nodejs_24}/bin/node ${./web}/generate.mjs ${./README.md} \
              ${self.packages.${system}.wasm} ${./examples} "${revision}" "$out/README.html" \
              ${self.packages.${system}.frontend}
          '';
          luajit = pkgs.luajit;
          growth = pkgs.writeShellScriptBin "pb-json-growth" ''
            export LUA_PATH="${library}/lua/?.lua"
            exec ${pkgs.luajit}/bin/luajit ${./tests/growth.lua}
          '';
          suite = self.checks.${system}.suite;
        } // (import ./wasm { inherit pkgs yyjson printable-binary cliHeader; core = wasmCore; }));
      checks = each (system: let
        p = self.packages.${system};
        pkgs = nixpkgs.legacyPackages.${system};
        wasi = pkgs.writeShellScript "pb-json-wasi" ''
          exec ${pkgs.wasmtime}/bin/wasmtime run -C cache=n --dir . --dir ${./examples} ${p.wasm}/pb-json-wasi.wasm "$@"
        '';
      in {
        frontend = p.frontend;
        frontendTests = p.frontendTests;
        rust = p.rust;
        suite = pkgs.runCommand "pb-json-check" {} ''
          test -e ${p.frontendTests}
          test -e ${p.rust}
          ${p.native}/bin/test-consumer
          ${p.ffiTest}/bin/test-ffi
          export LUA_PATH="${p.values}/lua/?.lua"
          ${p.luajit}/bin/luajit ${./tests/value.lua}
          export LUA_PATH="${p.library}/lua/?.lua"
          ${p.luajit}/bin/luajit ${./tests/document.lua}
          ${p.growth}/bin/pb-json-growth
          bash ${./tests/cli} ${p.default}/bin/pb-json ${./examples} ${platform.${system}}
          diff -ru ${./wat} ${p.wat}
          ${pkgs.nodejs_24}/bin/node ${./tests/readme.mjs} ${p.readme}/README.html \
            ${p.default}/bin/pb-json ${p.wasm} ${./examples} ${./README.md}
          ${pkgs.lib.optionalString pkgs.stdenv.isLinux ''
            # Chromium's Linux sandbox cannot nest inside the Nix build sandbox.
            # Only the self-contained local page is exercised here.
            (
              mkdir -p .nix-out
              ln -s ${p.readme} .nix-out/readme
              export HOME="$TMPDIR" PATH="${pkgs.chromium}/bin:$PATH"
              export FONTCONFIG_FILE=${pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; }}
              PB_JSON_NATIVE=${p.default}/bin/pb-json ${pkgs.nodejs_24}/bin/node ${./tests/browser.mjs}
            )
          ''}
          ${pkgs.nodejs_24}/bin/node ${./tests/wasm.mjs} ${p.wasm}/pb-json.wasm ${./examples} \
            ${p.default}/bin/pb-json ${p.wasm}/pb-json-wasi.wasm ${p.values}/character_map.txt
          mkdir wasi-test
          cd wasi-test
          bash ${./tests/cli} ${wasi} ${./examples} wasi-wasm32
          touch "$out"
        '';
      });
    };
}
