{
  description = "Uiua compiler";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];

      forAllSystems = nixpkgs.lib.genAttrs systems;
    in
    {
      packages = forAllSystems (
        system:
        let
          pkgs = import nixpkgs { inherit system; };

          externalResources = (fromTOML (builtins.readFile ./src/lsp/external-deps.toml)).resource;
          externalDeps = pkgs.runCommand "uiuac-external-deps" { } (
            ''
              mkdir -p "$out"
            ''
            + pkgs.lib.concatMapStrings (
              resource:
              let
                asset = pkgs.fetchurl {
                  inherit (resource) url;
                  hash = "sha256-${resource.checksum}";
                };
              in
              ''
                ln -s ${asset} "$out/"${pkgs.lib.escapeShellArg resource.destination}
              ''
            ) externalResources
          );
        in
        {
          default = pkgs.rustPlatform.buildRustPackage {
            pname = "uiua-compiler";
            version = (fromTOML (builtins.readFile ./Cargo.toml)).package.version;

            src = self;

            cargoLock = {
              lockFile = ./Cargo.lock;
              allowBuiltinFetchGit = true;
            };

            dontCargoUseSystemLibs = true;
            UIUAC_EXTERNAL_DEPS_DIR = "${externalDeps}";

            nativeBuildInputs = [
              pkgs.makeWrapper
            ];

            nativeCheckInputs = [
              pkgs.stdenv.cc
            ];

            # Make a native C compiler available at runtime.
            # Preserve the user's PATH preference.
            postInstall = ''
              wrapProgram $out/bin/uiuac \
                --suffix PATH : ${
                  pkgs.lib.makeBinPath [
                    pkgs.stdenv.cc
                  ]
                }
            '';

            meta = {
              description = "Uiua compiler";
              mainProgram = "uiuac";
            };
          };
        }
      );

      devShells = forAllSystems (
        system:
        let
          pkgs = import nixpkgs { inherit system; };
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              rustc
              cargo
              rustfmt
              clippy
              rust-analyzer

              # C development and debugging
              clang
              lldb
            ];

            CC = "${pkgs.clang}/bin/clang";
            RUST_BACKTRACE = "1";
          };
        }
      );

      formatter = forAllSystems (system: (import nixpkgs { inherit system; }).nixfmt);
    };
}
