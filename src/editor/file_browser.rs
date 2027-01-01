use eframe::egui::*;
use std::{
    fs,
    path::{Path, PathBuf},
};
pub struct Entry {
    pub path: PathBuf,
    pub folder: bool,
    pub size: u64,
}
#[derive(Default)]
pub struct Browser {
    pub directory: PathBuf,
    address: String,
    entries: Vec<Entry>,
    filter: usize,
    selected: Option<PathBuf>,
}
impl Browser {
    pub fn new(directory: PathBuf) -> Self {
        let address = directory.display().to_string();
        Self {
            directory,
            address,
            ..Default::default()
        }
    }
    pub fn navigate(&mut self, path: PathBuf) -> Result<(), String> {
        let canonical = path
            .canonicalize()
            .map_err(|e| format!("{} — {e}", path.display()))?;
        let mut entries = vec![];
        for entry in fs::read_dir(&canonical).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let meta = entry.metadata().map_err(|e| e.to_string())?;
            if meta.is_dir() || meta.is_file() {
                entries.push(Entry {
                    path: entry.path(),
                    folder: meta.is_dir(),
                    size: meta.len(),
                })
            }
        }
        entries.sort_by(|a, b| {
            b.folder.cmp(&a.folder).then_with(|| {
                a.path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_lowercase()
                    .cmp(&b.path.file_name().unwrap().to_string_lossy().to_lowercase())
            })
        });
        self.directory = canonical;
        self.address = self.directory.display().to_string();
        self.entries = entries;
        self.selected = None;
        Ok(())
    }
    pub fn resolve(&self, name: &str) -> PathBuf {
        let p = Path::new(name);
        if p.is_absolute() {
            p.to_owned()
        } else {
            self.directory.join(p)
        }
    }
    fn visible(&self, entry: &Entry) -> bool {
        if entry.folder || self.filter == 0 {
            return true;
        }
        let ext = entry
            .path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if self.filter == 2 {
            matches!(ext.as_str(), "md" | "markdown")
        } else {
            matches!(
                ext.as_str(),
                "txt"
                    | "text"
                    | "md"
                    | "markdown"
                    | "rs"
                    | "toml"
                    | "json"
                    | "yaml"
                    | "yml"
                    | "log"
                    | "csv"
            )
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        name: &mut String,
        error: &mut String,
        focus: &mut bool,
    ) -> bool {
        let mut navigate = None;
        let mut confirm = false;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.directory.parent().is_some(), Button::new("上へ"))
                .clicked()
            {
                navigate = self.directory.parent().map(PathBuf::from)
            }
            if ui.button("更新").clicked() {
                navigate = Some(self.directory.clone())
            }
            ui.label("フォルダー");
        });
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Place the real button first so its font, padding and the item gap are deducted.
                let move_clicked = ui.button("移動").clicked();
                let field = ui.add_sized(
                    vec2(ui.available_width().max(0.), ui.spacing().interact_size.y),
                    TextEdit::singleline(&mut self.address),
                );
                if move_clicked || field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    navigate = Some(self.resolve(&self.address));
                }
            });
        });
        ui.separator();
        ui.label("名前　　　　　　　　　　　　種類　　　　サイズ");
        let available = (ui.ctx().screen_rect().height() - 480.).clamp(40., 260.);
        ScrollArea::both()
            .id_salt("file-list")
            .max_height(available)
            .min_scrolled_height(available)
            .show(ui, |ui| {
                for entry in &self.entries {
                    if !self.visible(entry) {
                        continue;
                    }
                    let filename = entry.path.file_name().unwrap_or_default().to_string_lossy();
                    let label = if entry.folder {
                        format!("[フォルダー]  {filename}")
                    } else {
                        format!("{filename}     ファイル   {} B", entry.size)
                    };
                    let r = ui
                        .selectable_label(self.selected.as_ref() == Some(&entry.path), label)
                        .on_hover_text(entry.path.display().to_string());
                    if r.clicked() {
                        self.selected = Some(entry.path.clone());
                        *name = filename.to_string()
                    }
                    if r.double_clicked()
                        || r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                    {
                        if entry.folder {
                            navigate = Some(entry.path.clone())
                        } else {
                            *name = filename.to_string();
                            confirm = true
                        }
                    }
                }
            });
        ui.separator();
        ui.label("ファイル名 / パス");
        let field = ui.add_sized(
            vec2(ui.available_width(), ui.spacing().interact_size.y),
            TextEdit::singleline(name),
        );
        if *focus {
            field.request_focus();
            *focus = false
        }
        confirm |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ComboBox::from_label("表示する種類")
            .selected_text(["すべて", "テキスト", "Markdown"][self.filter])
            .show_ui(ui, |ui| {
                for (i, label) in ["すべて", "テキスト", "Markdown"].iter().enumerate() {
                    ui.selectable_value(&mut self.filter, i, *label);
                }
            });
        if let Some(path) = navigate {
            match self.navigate(path) {
                Ok(()) => {
                    error.clear();
                    name.clear();
                }
                Err(e) => *error = e,
            }
            return false;
        }
        confirm
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dialog_handles_long_paths_and_refresh_without_growth() {
        use crate::editor::{Action, Editor};
        let root = std::env::temp_dir().join(format!("openvivi-long-path-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let file = root.join(format!("{}.txt", "long-name".repeat(20)));
        fs::write(&file, "text").unwrap();
        let ctx = Context::default();
        crate::appearance::configure(&ctx);
        let mut editor = Editor::default();
        editor.ask(Action::Open);
        editor.browser.navigate(root.clone()).unwrap();
        let mut baseline = None;
        for n in 0..121 {
            if n == 30 {
                editor.browser.address = "very-long-path/".repeat(100);
                editor.input = "long-filename".repeat(100);
            }
            if n == 60 {
                editor.browser.navigate(root.clone()).unwrap();
                editor.browser.filter = 2;
            }
            if n == 90 {
                editor.error = "長いパスの読み込みに失敗しました。".repeat(20);
            }
            let mut rect = None;
            let _ = ctx.run(
                RawInput {
                    time: Some(n as f64 / 60.),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.))),
                    ..Default::default()
                },
                |ctx| rect = editor.show_dialog(ctx),
            );
            let rect = rect.unwrap();
            if n == 2 {
                let bounds = Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.)).shrink(16.);
                assert!((rect.center().x - bounds.center().x).abs() <= 1.);
                assert!(
                    (rect.center().y - bounds.center().y).abs() <= 8.,
                    "dialog {rect:?}, bounds {bounds:?}"
                );
                assert!(rect.width() <= 1200.);
                assert!(rect.height() <= 750.);
                assert!(rect.width() >= (bounds.width() * 0.75).min(1200.));
                assert!(rect.height() >= (bounds.height() * 0.75).min(750.));
                baseline = Some(rect)
            }
            if n > 2 {
                let before = baseline.unwrap();
                assert!((rect.width() - before.width()).abs() <= 1.);
                assert!((rect.left() - before.left()).abs() <= 1.);
            }
        }
        fs::remove_file(file).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn lists_folders_filters_and_relative_names() {
        let root = std::env::temp_dir().join(format!("openvivi-browser-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("folder")).unwrap();
        fs::write(root.join("日本 語.md"), "本文").unwrap();
        fs::write(root.join("a.txt"), "x").unwrap();
        let mut b = Browser::new(root.clone());
        b.navigate(root.clone()).unwrap();
        assert!(b.entries[0].folder);
        b.filter = 2;
        assert_eq!(b.entries.iter().filter(|e| b.visible(e)).count(), 2);
        assert_eq!(
            b.resolve("new.md"),
            root.canonicalize().unwrap().join("new.md")
        );
        assert!(b.navigate(root.join("absent")).is_err());
        assert_eq!(b.entries.len(), 3);
        fs::remove_file(root.join("a.txt")).unwrap();
        fs::remove_file(root.join("日本 語.md")).unwrap();
        fs::remove_dir(root.join("folder")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
