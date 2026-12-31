{
  description = "Arabic sentence lookup for GoldenDict-ng";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

  outputs = { self, nixpkgs }:
    let
      forLinux = nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ];
    in {
      packages = forLinux (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          manifest = builtins.fromTOML (builtins.readFile ./Cargo.toml);
          program = pkgs.rustPlatform.buildRustPackage {
            pname = manifest.package.name;
            inherit (manifest.package) version;
            src = pkgs.lib.fileset.toSource {
              root = ./.;
              fileset = pkgs.lib.fileset.unions [
                ./Cargo.toml ./Cargo.lock ./src ./assets ./tests ./LICENSE ./README.md
              ];
            };
            cargoLock.lockFile = ./Cargo.lock;
            # Avoid linking every test with the release profile’s full LTO.
            checkType = "debug";
            GD_ARABIC_TEST_DATA = "";
            nativeCheckInputs = [ pkgs.python3 ]; # tests/receiver.rs
            meta = {
              mainProgram = "gd-arabic";
              license = pkgs.lib.licenses.gpl3Plus;
              inherit (manifest.package) description;
            };
          };
          setup = pkgs.writeShellApplication {
            name = "gd-arabic-setup";
            runtimeInputs = [ program pkgs.curl pkgs.unzip pkgs.coreutils pkgs.gnugrep ];
            text = ''
              exec ${pkgs.bash}/bin/bash ${./packaging/linux.sh} --data-only
            '';
          };
        in {
          default = pkgs.symlinkJoin {
            name = "gd-arabic-${manifest.package.version}";
            paths = [ program setup ];
            meta = program.meta;
          };
          gd-arabic = program;
        });
    };
}
