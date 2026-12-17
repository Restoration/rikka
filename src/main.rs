mod app;
mod doc;
mod fonts;
mod layout;
mod templates;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Collage")
            .with_app_id("collage")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([900.0, 600.0])
            .with_drag_and_drop(true),
        event_loop_builder: prefer_x11(),
        ..Default::default()
    };
    eframe::run_native("Collage", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}

/// winit 0.30 の Wayland バックエンドはファイルのドラッグ&ドロップを受け取れないため、
/// X11 (XWayland) が使えるならそちらで起動する。`COLLAGE_BACKEND=wayland` で無効化できる。
#[cfg(target_os = "linux")]
fn prefer_x11() -> Option<eframe::EventLoopBuilderHook> {
    use winit::platform::x11::EventLoopBuilderExtX11;
    let has_x11 = std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty());
    let force_wayland = std::env::var("COLLAGE_BACKEND").is_ok_and(|b| b.eq_ignore_ascii_case("wayland"));
    if !has_x11 || force_wayland {
        return None;
    }
    Some(Box::new(|builder| {
        builder.with_x11();
    }))
}

#[cfg(not(target_os = "linux"))]
fn prefer_x11() -> Option<eframe::EventLoopBuilderHook> {
    None
}
