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
        ..Default::default()
    };
    eframe::run_native("Collage", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
