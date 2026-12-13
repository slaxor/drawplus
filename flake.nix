{
  description = "drawplus";
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-25.11";
    rust-overlay.url = "github:oxalica/rust-overlay";
  };
  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      pkgs = import nixpkgs {
        system = "x86_64-linux";
        overlays = [ rust-overlay.overlays.default ];
      };
      rust = pkgs.rust-bin.stable.latest.default.override {
        extensions = [
          "rust-src"
          "rust-analyzer"
        ];
        targets = [ "wasm32-unknown-unknown" ];
      };
      runtimeLibs = with pkgs; [
        wayland
        libxkbcommon
        xorg.libX11
        xorg.libXcursor
        xorg.libXi
        xorg.libXrandr
      ];
      runtimePath = pkgs.lib.makeLibraryPath runtimeLibs;
      cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);
    in
    {
      packages.x86_64-linux.default = pkgs.rustPlatform.buildRustPackage {
        pname = "drawplus";
        version = cargoToml.workspace.package.version;
        src = ./.;
        cargoLock = {
          lockFile = ./Cargo.lock;
          outputHashes = builtins.fromJSON (builtins.readFile ./outputHashes.json);
        };
        nativeBuildInputs = [ pkgs.makeWrapper ];
        postFixup = ''
          patchelf --add-rpath ${runtimePath} $out/bin/drawplus
          wrapProgram $out/bin/drawplus --prefix PATH : ${pkgs.fontconfig.bin}/bin
        '';
        postInstall = ''
          install -Dm644 packaging/drawplus.desktop -t $out/share/applications
          install -Dm644 packaging/drawplus.xml -t $out/share/mime/packages
        '';
      };
      devShells.x86_64-linux.default = pkgs.mkShell {
        packages = [
          rust
          pkgs.just
          pkgs.jq
          pkgs.cargo-nextest
          pkgs.fontconfig.bin
        ];
        LD_LIBRARY_PATH = runtimePath;
      };
    };
}
