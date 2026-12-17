{
  description = "Collage - シンプルな写真コラージュエディタ";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});

      # winit / glutin / glow が実行時に dlopen するライブラリ
      runtimeLibs = pkgs: with pkgs; [
        libGL
        libxkbcommon
        wayland
        vulkan-loader
        libx11
        libxcb
        libxcursor
        libxi
        libxrandr
      ];

      cjkFont = pkgs: "${pkgs.noto-fonts-cjk-sans}/share/fonts/opentype/noto-cjk/NotoSansCJK-VF.otf.ttc";
    in
    {
      packages = forAll (pkgs: rec {
        collage = pkgs.rustPlatform.buildRustPackage {
          pname = "collage";
          version = "0.1.0";
          src = self;
          cargoLock.lockFile = ./Cargo.lock;

          nativeBuildInputs = [ pkgs.makeWrapper ];

          postFixup = ''
            patchelf --add-rpath ${pkgs.lib.makeLibraryPath (runtimeLibs pkgs)} $out/bin/collage
            wrapProgram $out/bin/collage --set-default COLLAGE_CJK_FONT ${cjkFont pkgs}
          '';

          meta.mainProgram = "collage";
        };
        default = collage;
      });

      apps = forAll (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.system}.collage}/bin/collage";
        };
      });

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [ cargo rustc rustfmt clippy rust-analyzer gcc pkg-config ];
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (runtimeLibs pkgs);
          COLLAGE_CJK_FONT = cjkFont pkgs;
        };
      });
    };
}
