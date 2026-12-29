mod document;
mod editor;
use editor::Editor;
use eframe::egui::*;
mod appearance;

fn main() -> eframe::Result {
    let mut app = Editor::default();
    app.load_preferences();
    for p in std::env::args_os().skip(1) {
        app.open(p.into())
    }
    eframe::run_native(
        "OpenViVi",
        eframe::NativeOptions {
            viewport: ViewportBuilder::default()
                .with_inner_size([1600., 880.])
                .with_min_inner_size([360., 260.]),
            ..Default::default()
        },
        Box::new(move |cc| {
            appearance::configure(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}
