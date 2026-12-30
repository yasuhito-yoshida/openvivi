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
                .with_decorations(false)
                .with_resizable(true)
                .with_min_inner_size([360., 260.])
                .with_icon(
                    eframe::icon_data::from_png_bytes(include_bytes!(
                        "../assets/openvivi-icon.png"
                    ))
                    .expect("アプリアイコンを読み込めません"),
                ),
            ..Default::default()
        },
        Box::new(move |cc| {
            appearance::configure(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}
