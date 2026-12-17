//! Loads a Japanese font (egui's default fonts have no CJK glyphs)

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use std::path::PathBuf;
use std::sync::Arc;

fn candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(p) = std::env::var_os("RIKKA_CJK_FONT") {
        v.push(PathBuf::from(p));
    }
    if let Ok(out) = std::process::Command::new("fc-match").args(["-f", "%{file}", "sans:lang=ja"]).output() {
        if out.status.success() {
            v.push(PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()));
        }
    }
    v
}

pub fn setup(ctx: &egui::Context) {
    let Some(bytes) = candidates().into_iter().find_map(|p| std::fs::read(p).ok()) else {
        eprintln!("warning: no Japanese font found; Japanese text will not render (set RIKKA_CJK_FONT to a font file)");
        return;
    };
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("cjk".into(), Arc::new(FontData::from_owned(bytes)));
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.entry(fam).or_default().push("cjk".into());
    }
    ctx.set_fonts(fonts);
}
