//! UI language (English / Japanese) and every user-visible string.

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Ja,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Ja];

    /// Name shown in the language selector (always in its own language)
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ja => "日本語",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ja => "ja",
        }
    }

    /// Accepts "en" / "ja" as well as locale-style values such as "ja_JP.UTF-8"
    fn from_code(s: &str) -> Option<Lang> {
        let s = s.trim().to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| s.starts_with(l.code()))
    }

    /// `RIKKA_LANG` wins, then the saved choice, then English
    pub fn load() -> Lang {
        std::env::var("RIKKA_LANG")
            .ok()
            .and_then(|s| Lang::from_code(&s))
            .or_else(|| Lang::from_code(&std::fs::read_to_string(config_file()?).ok()?))
            .unwrap_or_default()
    }

    /// Remember the choice for the next launch (best effort)
    pub fn save(self) {
        let Some(path) = config_file() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, self.code());
    }

    pub fn t(self) -> &'static Tr {
        match self {
            Lang::En => &EN,
            Lang::Ja => &JA,
        }
    }

    pub fn loading(self, left: usize) -> String {
        match self {
            Lang::En => format!("Loading… {left} left"),
            Lang::Ja => format!("読み込み中… 残り {left}"),
        }
    }

    pub fn output_size(self, w: u32, h: u32) -> String {
        match self {
            Lang::En => format!("Output size: {w} × {h}"),
            Lang::Ja => format!("出力サイズ: {w} × {h}"),
        }
    }

    pub fn thumb_tooltip(self, name: &str, w: u32, h: u32) -> String {
        match self {
            Lang::En => format!("{name}\n{w}×{h}\nClick to place in the selected cell / × or right-click to remove from the list"),
            Lang::Ja => format!("{name}\n{w}×{h}\nクリックで選択中のセルに配置 / × か右クリックで一覧から削除"),
        }
    }
}

fn config_file() -> Option<PathBuf> {
    let non_empty = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = non_empty("XDG_CONFIG_HOME")
        .or_else(|| non_empty("APPDATA"))
        .or_else(|| non_empty("HOME").map(|h| h.join(".config")))?;
    Some(dir.join("rikka").join("lang"))
}

/// Fixed strings. Ones that embed values are methods on [`Lang`] or [`Status`].
pub struct Tr {
    pub layout: &'static str,
    pub count: &'static str,
    pub photos: &'static str,
    pub add: &'static str,
    pub remove_from_list: &'static str,
    pub canvas: &'static str,
    pub aspect: &'static str,
    /// Same order as `app::ASPECTS`
    pub aspects: [&'static str; 8],
    pub spacing: &'static str,
    pub margin: &'static str,
    pub radius: &'static str,
    pub background: &'static str,
    pub selected_cell: &'static str,
    pub select_hint: &'static str,
    pub zoom: &'static str,
    pub reset_position: &'static str,
    pub remove_photo: &'static str,
    pub place_from_file: &'static str,
    pub export: &'static str,
    pub long_side: &'static str,
    pub quality: &'static str,
    pub export_button: &'static str,
    pub exporting: &'static str,
    pub undo: &'static str,
    pub redo: &'static str,
    pub hint: &'static str,
    pub dlg_pick: &'static str,
    pub dlg_images: &'static str,
    pub dlg_export: &'static str,
}

static EN: Tr = Tr {
    layout: "Layout",
    count: "Photos:",
    photos: "Photos",
    add: "+ Add",
    remove_from_list: "Remove from list",
    canvas: "Canvas",
    aspect: "Aspect",
    aspects: [
        "1:1 Square",
        "4:5 Instagram",
        "3:4 Portrait",
        "2:3 Portrait",
        "9:16 Story",
        "4:3 Landscape",
        "3:2 Landscape",
        "16:9 Wide",
    ],
    spacing: "Spacing",
    margin: "Margin",
    radius: "Rounding",
    background: "Background",
    selected_cell: "Selected cell",
    select_hint: "Click a cell on the canvas to select it",
    zoom: "Zoom",
    reset_position: "Reset position",
    remove_photo: "Remove photo",
    place_from_file: "Place from file…",
    export: "Export",
    long_side: "Long side",
    quality: "Quality",
    export_button: "Export…",
    exporting: "Exporting…",
    undo: "Undo",
    redo: "Redo",
    hint: "Drag: move / Drag out of cell: swap / Wheel: zoom / Drag border: resize",
    dlg_pick: "Select photos",
    dlg_images: "Images",
    dlg_export: "Export collage",
};

static JA: Tr = Tr {
    layout: "レイアウト",
    count: "枚数:",
    photos: "写真",
    add: "+ 追加",
    remove_from_list: "一覧から削除",
    canvas: "キャンバス",
    aspect: "比率",
    aspects: [
        "1:1 正方形",
        "4:5 Instagram",
        "3:4 縦",
        "2:3 縦",
        "9:16 ストーリー",
        "4:3 横",
        "3:2 横",
        "16:9 ワイド",
    ],
    spacing: "間隔",
    margin: "余白",
    radius: "角丸",
    background: "背景色",
    selected_cell: "選択中のセル",
    select_hint: "キャンバス上のセルをクリックで選択",
    zoom: "ズーム",
    reset_position: "位置リセット",
    remove_photo: "写真を外す",
    place_from_file: "ファイルから配置…",
    export: "書き出し",
    long_side: "長辺",
    quality: "品質",
    export_button: "書き出す…",
    exporting: "書き出し中…",
    undo: "元に戻す",
    redo: "やり直す",
    hint: "ドラッグ: 位置調整 / セル外へドラッグ: 入れ替え / ホイール: ズーム / 境界ドラッグ: サイズ変更",
    dlg_pick: "写真を選択",
    dlg_images: "画像",
    dlg_export: "コラージュを書き出し",
};

/// Status bar message, kept as data so it follows a language switch
pub enum Status {
    Welcome,
    PhotoCount(usize),
    LoadFailed { name: String, err: String },
    Exporting(u32, u32),
    Exported(PathBuf),
    ExportFailed(String),
    Undone,
    Redone,
}

impl Status {
    pub fn text(&self, lang: Lang) -> String {
        use Lang::{En, Ja};
        match (self, lang) {
            (Status::Welcome, En) => "Add photos to get started (drag and drop works too)".into(),
            (Status::Welcome, Ja) => "写真を追加してください (ドラッグ&ドロップ可)".into(),
            (Status::PhotoCount(1), En) => "1 photo".into(),
            (Status::PhotoCount(n), En) => format!("{n} photos"),
            (Status::PhotoCount(n), Ja) => format!("写真 {n} 枚"),
            (Status::LoadFailed { name, err }, En) => format!("Failed to load {name} ({err})"),
            (Status::LoadFailed { name, err }, Ja) => format!("読み込み失敗: {name} ({err})"),
            (Status::Exporting(w, h), En) => format!("Exporting… ({w}×{h})"),
            (Status::Exporting(w, h), Ja) => format!("書き出し中… ({w}×{h})"),
            (Status::Exported(p), En) => format!("Exported: {}", p.display()),
            (Status::Exported(p), Ja) => format!("書き出しました: {}", p.display()),
            (Status::ExportFailed(e), En) => format!("Export failed: {e}"),
            (Status::ExportFailed(e), Ja) => format!("書き出し失敗: {e}"),
            (Status::Undone, En) => "Undone".into(),
            (Status::Undone, Ja) => "元に戻しました".into(),
            (Status::Redone, En) => "Redone".into(),
            (Status::Redone, Ja) => "やり直しました".into(),
        }
    }
}
