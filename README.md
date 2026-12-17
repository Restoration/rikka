# Collage

Rust (egui + tiny-skia) 製のシンプルな写真コラージュエディタ。

## 実行

```sh
nix run . -- 写真1.jpg 写真2.jpg   # 起動引数で写真を読み込める
nix build                          # ./result/bin/collage
nix develop -c cargo run           # 開発
```

## 操作

- 左: 枚数→テンプレート選択、写真の追加 (D&D可)。サムネイルクリックで選択セルに配置、
  ホバーで出る × か右クリックで一覧から削除
- キャンバス: 空セルをクリックで写真追加 / ドラッグで位置調整 / セル外へドラッグで入れ替え /
  ホイール・ピンチでズーム / 境界をドラッグでサイズ変更 /
  ホバーで出る右上の × か Delete キーで写真を外す
- 右: 比率・間隔・余白・角丸・背景色、書き出し (PNG / JPEG、長辺 px 指定)
- Ctrl+Z で元に戻す / Ctrl+Shift+Z・Ctrl+Y でやり直す (下部のボタンでも可)

Linux では、ファイルのドラッグ&ドロップを受け取るために X11 (XWayland) で起動する
(winit 0.30 の Wayland バックエンドが未対応のため)。`COLLAGE_BACKEND=wayland` でネイティブ Wayland に戻せる。

## 構成

- `src/layout.rs` レイアウト = 縦横分割の木。セル矩形と仕切りを計算
- `src/templates.rs` 1〜9枚用テンプレート
- `src/doc.rs` 文書モデルと描画 (プレビューと書き出しで共通、書き出しは原寸画像から Lanczos3)
- `src/app.rs` UI
