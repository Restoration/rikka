{
  description = "Rikka - シンプルな写真コラージュエディタ";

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
        rikka = pkgs.rustPlatform.buildRustPackage {
          pname = "rikka";
          version = "0.1.0";
          src = self;
          cargoLock.lockFile = ./Cargo.lock;

          nativeBuildInputs = [ pkgs.makeWrapper pkgs.copyDesktopItems ];

          desktopItems = [
            (pkgs.makeDesktopItem {
              name = "rikka";
              desktopName = "Rikka";
              comment = "シンプルな写真コラージュエディタ";
              exec = "rikka %F";
              icon = "rikka";
              categories = [ "Graphics" "Photography" ];
              mimeTypes = [ "image/jpeg" "image/png" "image/webp" "image/gif" "image/bmp" "image/tiff" ];
              startupWMClass = "rikka";
            })
          ];

          postInstall = ''
            install -Dm644 assets/icon.svg $out/share/icons/hicolor/scalable/apps/rikka.svg
            install -Dm644 assets/icon.png $out/share/icons/hicolor/256x256/apps/rikka.png
          '';

          postFixup = ''
            patchelf --add-rpath ${pkgs.lib.makeLibraryPath (runtimeLibs pkgs)} $out/bin/rikka
            wrapProgram $out/bin/rikka --set-default RIKKA_CJK_FONT ${cjkFont pkgs}
          '';

          meta = {
            description = "シンプルな写真コラージュエディタ";
            license = pkgs.lib.licenses.mit;
            mainProgram = "rikka";
          };
        };
        default = rikka;
      });

      apps = forAll (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.system}.rikka}/bin/rikka";
        };
      });

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [ cargo rustc rustfmt clippy rust-analyzer gcc pkg-config ];
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (runtimeLibs pkgs);
          RIKKA_CJK_FONT = cjkFont pkgs;
        };
      });
    };
}
