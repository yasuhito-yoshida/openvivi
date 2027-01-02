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
    name_width: f32,
    kind_width: f32,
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

    fn column_widths(&mut self, total_width: f32) -> [f32; 3] {
        const SEPARATOR_WIDTH: f32 = 10.;
        let content_width = (total_width - SEPARATOR_WIDTH * 2.).max(0.);
        let min_name = (content_width * 0.38).min(116.);
        let min_kind = (content_width * 0.18).min(68.);
        let min_size = (content_width * 0.16).min(64.);
        let max_name = (content_width - min_kind - min_size).max(min_name);
        if self.name_width <= 0. {
            self.name_width = (content_width * 0.58).clamp(min_name, max_name);
        }
        self.name_width = self.name_width.clamp(min_name, max_name);
        let max_kind = (content_width - self.name_width - min_size).max(min_kind);
        if self.kind_width <= 0. {
            self.kind_width = (content_width * 0.22).clamp(min_kind, max_kind);
        }
        self.kind_width = self.kind_width.clamp(min_kind, max_kind);
        let size_width = (content_width - self.name_width - self.kind_width).max(0.);
        [self.name_width, self.kind_width, size_width]
    }

    fn resize_column(&mut self, column: usize, delta: f32, total_width: f32) {
        const SEPARATOR_WIDTH: f32 = 10.;
        let content_width = (total_width - SEPARATOR_WIDTH * 2.).max(0.);
        let min_name = (content_width * 0.38).min(116.);
        let min_kind = (content_width * 0.18).min(68.);
        let min_size = (content_width * 0.16).min(64.);
        match column {
            0 => {
                let max_name = (content_width - min_kind - min_size).max(min_name);
                self.name_width = (self.name_width + delta).clamp(min_name, max_name);
            }
            1 => {
                let max_kind = (content_width - self.name_width - min_size).max(min_kind);
                self.kind_width = (self.kind_width + delta).clamp(min_kind, max_kind);
            }
            _ => {}
        }
    }

    fn draw_separator(ui: &mut Ui, height: f32) -> Response {
        let (rect, response) = ui.allocate_exact_size(vec2(10., height), Sense::drag());
        let color = if response.hovered() || response.dragged() {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "|",
            FontId::proportional(16.),
            color,
        );
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        response.on_hover_text("ドラッグして列幅を調整")
    }

    fn draw_row(
        ui: &mut Ui,
        widths: [f32; 3],
        filename: &str,
        kind: &str,
        size: &str,
        selected: bool,
        path: &Path,
    ) -> Response {
        let height = ui.spacing().interact_size.y.max(24.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            let name = ui
                .add_sized(
                    vec2(widths[0], height),
                    Button::new(filename).selected(selected).truncate(),
                )
                .on_hover_text(path.display().to_string());
            ui.add_sized(vec2(10., height), Label::new("|"));
            ui.add_sized(vec2(widths[1], height), Label::new(kind).truncate());
            ui.add_sized(vec2(10., height), Label::new("|"));
            ui.add_sized(vec2(widths[2], height), Label::new(size).truncate());
            name
        })
        .inner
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
        let table_width = ui.available_width();
        let widths = self.column_widths(table_width);
        let header_height = ui.spacing().interact_size.y.max(24.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.add_sized(vec2(widths[0], header_height), Label::new("名前"));
            let separator = Self::draw_separator(ui, header_height);
            if separator.dragged() {
                self.resize_column(0, ui.input(|input| input.pointer.delta().x), table_width);
            }
            ui.add_sized(vec2(widths[1], header_height), Label::new("種類"));
            let separator = Self::draw_separator(ui, header_height);
            if separator.dragged() {
                self.resize_column(1, ui.input(|input| input.pointer.delta().x), table_width);
            }
            ui.add_sized(vec2(widths[2], header_height), Label::new("サイズ"));
        });
        let reserve = ui.spacing().interact_size.y * 4. + ui.spacing().item_spacing.y * 5. + 20.;
        let list_height = (ui.available_height() - reserve).clamp(60., 560.);
        ScrollArea::vertical()
            .id_salt("file-list")
            .max_height(list_height)
            .min_scrolled_height(list_height)
            .show(ui, |ui| {
                ui.set_min_width(table_width);
                if let Some(parent) = self.directory.parent().map(Path::to_path_buf) {
                    let selected = self.selected.as_ref() == Some(&parent);
                    let response = Self::draw_row(
                        ui,
                        widths,
                        "[フォルダー] ..",
                        "フォルダー",
                        "",
                        selected,
                        &parent,
                    );
                    if response.clicked() {
                        self.selected = Some(parent.clone());
                        *name = "..".to_owned();
                    }
                    if response.double_clicked()
                        || response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter))
                    {
                        navigate = Some(parent);
                    }
                }
                let entries = self
                    .entries
                    .iter()
                    .filter(|entry| self.visible(entry))
                    .map(|entry| {
                        (
                            entry.path.clone(),
                            entry.folder,
                            entry.size,
                            entry
                                .path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned(),
                        )
                    })
                    .collect::<Vec<_>>();
                for (path, folder, bytes, filename) in entries {
                    let selected = self.selected.as_ref() == Some(&path);
                    let size = if folder {
                        String::new()
                    } else {
                        format!("{bytes} B")
                    };
                    let response = Self::draw_row(
                        ui,
                        widths,
                        &filename,
                        if folder {
                            "フォルダー"
                        } else {
                            "ファイル"
                        },
                        &size,
                        selected,
                        &path,
                    );
                    if response.clicked() {
                        self.selected = Some(path.clone());
                        *name = filename.clone();
                    }
                    if response.double_clicked()
                        || response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter))
                    {
                        if folder {
                            navigate = Some(path);
                        } else {
                            *name = filename;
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

    pub(super) fn show_filter(&mut self, ui: &mut Ui) {
        if ui.available_width() > 440. {
            ui.label("表示する種類");
        }
        ComboBox::from_id_salt("file-type-filter")
            .selected_text(["すべて", "テキスト", "Markdown"][self.filter])
            .width(112.)
            .show_ui(ui, |ui| {
                for (index, label) in ["すべて", "テキスト", "Markdown"].iter().enumerate() {
                    ui.selectable_value(&mut self.filter, index, *label);
                }
            });
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn collect_text(shape: &epaint::Shape, texts: &mut Vec<(String, Pos2)>) {
        match shape {
            epaint::Shape::Text(text) => {
                texts.push((text.galley.job.text.to_string(), text.pos));
            }
            epaint::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_text(shape, texts);
                }
            }
            _ => {}
        }
    }

    fn rendered_texts(output: &FullOutput) -> Vec<(String, Pos2)> {
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect_text(&clipped.shape, &mut texts);
        }
        texts
    }

    fn render_browser(browser: &mut Browser, screen: Vec2) -> FullOutput {
        let ctx = Context::default();
        let mut name = String::new();
        let mut error = String::new();
        let mut focus = false;
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    browser.show(ui, &mut name, &mut error, &mut focus);
                });
            },
        )
    }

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
                assert!(
                    (rect.center().x - bounds.center().x).abs() <= 1.,
                    "dialog {rect:?}, bounds {bounds:?}"
                );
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

    #[test]
    fn parent_folder_row_and_aligned_resizable_columns_are_rendered() {
        let root =
            std::env::temp_dir().join(format!("openvivi-browser-columns-{}", std::process::id()));
        fs::create_dir_all(root.join("child")).unwrap();
        fs::write(root.join("sample.txt"), "text").unwrap();
        let mut browser = Browser::new(root.clone());
        browser.navigate(root.clone()).unwrap();

        let output = render_browser(&mut browser, vec2(900., 700.));
        let texts = rendered_texts(&output);
        assert!(
            texts
                .iter()
                .any(|(text, _)| text.contains("[フォルダー] ..")),
            "parent-folder row must be visible in the listing"
        );
        for header in ["名前", "種類", "サイズ"] {
            assert!(
                texts.iter().any(|(text, _)| text == header),
                "column header {header:?} must be rendered separately"
            );
        }
        assert!(
            texts.iter().any(|(text, _)| text == "|"),
            "visible column separators must be rendered"
        );

        fs::remove_file(root.join("sample.txt")).unwrap();
        fs::remove_dir(root.join("child")).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn double_clicking_parent_folder_row_navigates_to_parent() {
        let root =
            std::env::temp_dir().join(format!("openvivi-browser-parent-{}", std::process::id()));
        let child = root.join("child");
        fs::create_dir_all(&child).unwrap();
        let mut browser = Browser::new(child.clone());
        browser.navigate(child.clone()).unwrap();
        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(900., 700.));
        let mut name = String::new();
        let mut error = String::new();
        let mut focus = false;
        let output = ctx.run(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    browser.show(ui, &mut name, &mut error, &mut focus);
                });
            },
        );
        let parent_row = rendered_texts(&output)
            .into_iter()
            .find(|(text, _)| text.contains("[フォルダー] .."))
            .map(|(_, pos)| pos + vec2(2., 4.))
            .unwrap();
        let click = |pressed, pos| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for (time, events) in [
            (
                0.1,
                vec![Event::PointerMoved(parent_row), click(true, parent_row)],
            ),
            (0.2, vec![click(false, parent_row)]),
            (0.3, vec![click(true, parent_row)]),
            (0.4, vec![click(false, parent_row)]),
        ] {
            let _ = ctx.run(
                RawInput {
                    time: Some(time),
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        browser.show(ui, &mut name, &mut error, &mut focus);
                    });
                },
            );
        }
        assert_eq!(browser.directory, root.canonicalize().unwrap());
        fs::remove_dir(child).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn dragging_a_column_separator_changes_its_width() {
        let root =
            std::env::temp_dir().join(format!("openvivi-browser-resize-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let mut browser = Browser::new(root.clone());
        browser.navigate(root.clone()).unwrap();
        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(900., 520.));
        let mut name = String::new();
        let mut error = String::new();
        let mut focus = false;
        let first = ctx.run(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    browser.show(ui, &mut name, &mut error, &mut focus);
                });
            },
        );
        let separator = rendered_texts(&first)
            .into_iter()
            .find(|(text, _)| text == "|")
            .map(|(_, position)| position + vec2(4., 8.))
            .unwrap();
        let old_width = browser.name_width;
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(screen),
                events: vec![
                    Event::PointerMoved(separator),
                    Event::PointerButton {
                        pos: separator,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    browser.show(ui, &mut name, &mut error, &mut focus);
                });
            },
        );
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(screen),
                events: vec![Event::PointerMoved(separator + vec2(40., 0.))],
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    browser.show(ui, &mut name, &mut error, &mut focus);
                });
            },
        );
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(screen),
                events: vec![Event::PointerButton {
                    pos: separator + vec2(40., 0.),
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    browser.show(ui, &mut name, &mut error, &mut focus);
                });
            },
        );
        assert!(browser.name_width > old_width + 20.);
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn file_list_uses_more_height_before_the_filename_field() {
        let root = std::env::temp_dir().join(format!(
            "openvivi-browser-list-height-{}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let mut browser = Browser::new(root.clone());
        browser.entries = (0..20)
            .map(|index| Entry {
                path: root.join(format!("item-{index:02}.txt")),
                folder: false,
                size: index,
            })
            .collect();
        let output = render_browser(&mut browser, vec2(900., 480.));
        let visible_rows = rendered_texts(&output)
            .iter()
            .filter(|(text, _)| text.starts_with("item-"))
            .count();
        assert!(
            visible_rows >= 4,
            "the taller file list should show at least 4 rows, got {visible_rows}"
        );
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn file_filter_and_open_button_share_an_aligned_action_row() {
        use crate::editor::{Action, Editor};

        let ctx = Context::default();
        let mut editor = Editor::default();
        editor.ask(Action::Open);
        editor.browser.navigate(std::env::temp_dir()).unwrap();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 800.))),
            ..Default::default()
        };
        let mut output = ctx.run(input.clone(), |ctx| {
            editor.show_dialog(ctx);
        });
        for _ in 0..3 {
            output = ctx.run(input.clone(), |ctx| {
                editor.show_dialog(ctx);
            });
        }
        let texts = rendered_texts(&output);
        let y_for = |label: &str| {
            texts
                .iter()
                .find(|(text, _)| text.contains(label))
                .map(|(_, pos)| pos.y)
                .unwrap_or_else(|| panic!("missing rendered label {label:?}; texts={texts:?}"))
        };
        let all_y = y_for("すべて");
        let open_y = y_for("開く");
        assert!(
            (all_y - open_y).abs() <= 2.,
            "filter and open button must share an action row: all={all_y}, open={open_y}"
        );
    }
}
