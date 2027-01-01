mod commands;
mod edit;
mod ex;
mod ex_lines;
mod file_browser;
mod file_menu;
mod markdown;
mod marks;
mod menu;
mod printing;
mod recent;
mod romaji;
mod search;
mod settings;
mod substitute;
mod syntax;
mod tabs;
mod vi;
#[cfg(test)]
mod vi_tests;
use tabs::Tab;
mod agent;
mod dialog;
mod ime_trace;
mod input;
#[cfg(test)]
mod tests;
mod toolbar;
mod ui;
mod windows_dialog;
use crate::document::Document;
use eframe::egui::{Context, ViewportCommand};
use input::Mode;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq)]
enum Action {
    New,
    Open,
    Save,
    SaveAs,
    Overwrite,
    Quit,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RegisterKind {
    Line,
    Character,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Register {
    pub text: String,
    pub kind: RegisterKind,
}

pub(crate) struct Editor {
    tools: commands::Tools,
    recent: recent::Recent,
    browser: file_browser::Browser,
    vi: vi::Vi,
    file_marks: std::collections::HashMap<char, marks::FileMark>,
    ex_register: Option<Register>,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    reveal: bool,
    saving_all: bool,
    error: String,
    dialog: Option<Action>,
    input: String,
    focus: bool,
    closing: bool,
    icons: Option<eframe::egui::TextureHandle>,
    md_icon: Option<eframe::egui::TextureHandle>,
    codex_icon: Option<eframe::egui::TextureHandle>,
    agent: agent::AgentPane,
    preferences: settings::Preferences,
    settings_store: settings::SettingsStore,
    settings_draft: Option<settings::Preferences>,
    encoding_retry: Option<PathBuf>,
}

impl Default for Editor {
    fn default() -> Self {
        let mut settings_store = settings::SettingsStore::new();
        let preferences = settings_store.load().unwrap_or_default();
        let mut initial = Tab::default();
        initial.show_line_numbers.0 = preferences.line_numbers;
        initial.doc.set_encoding(preferences.new_encoding);
        initial.doc.set_crlf(match preferences.new_line_ending {
            settings::NewLineEnding::Os => cfg!(windows),
            settings::NewLineEnding::Lf => false,
            settings::NewLineEnding::Crlf => true,
        });
        Self {
            tools: Default::default(),
            recent: Default::default(),
            browser: Default::default(),
            vi: Default::default(),
            file_marks: Default::default(),
            ex_register: None,
            tabs: vec![initial],
            active: 0,
            next_id: 1,
            reveal: true,
            saving_all: false,
            error: String::new(),
            dialog: None,
            input: String::new(),
            focus: false,
            closing: false,
            icons: None,
            md_icon: None,
            codex_icon: None,
            agent: Default::default(),
            preferences,
            settings_store,
            settings_draft: None,
            encoding_retry: None,
        }
    }
}
impl Editor {
    pub(crate) fn open(&mut self, path: PathBuf) {
        if let Some(index) = self.find_path(&path) {
            self.switch(index);
            self.remember_file(&path);
            self.dialog = None;
            return;
        }
        match Document::load(&path) {
            Ok(doc) => {
                if self.tabs.len() == 1
                    && self.tabs[0].id == 0
                    && self.tabs[0].doc.path().is_none()
                    && !self.tabs[0].doc.dirty()
                {
                    self.tabs.clear();
                }
                self.remember_file(&path);
                self.tools.log.push(format!("読込 {}", path.display()));
                self.add(doc);
            }
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                self.encoding_retry = Some(path.clone());
                self.error = format!("{} はUTF-8として読めません", path.display());
            }
            Err(e) => self.error = format!("読込失敗 {} — {e}", path.display()),
        }
    }
    fn write(&mut self, path: PathBuf) {
        if self
            .find_path(&path)
            .is_some_and(|i| i != self.active || self.tabs[i].edit.readonly)
        {
            self.error = "別のタブで開いているか、読み取り専用です".into();
            return;
        }
        let name = path.display().to_string();
        let history_path = path.clone();
        let previous_path = self.tabs[self.active].doc.path().map(PathBuf::from);
        match self.tabs[self.active].doc.save(path) {
            Ok(()) => {
                self.update_file_mark_path(previous_path.as_deref(), &history_path);
                self.error.clear();
                self.dialog = None;
                self.remember_file(&history_path);
                self.tools.log.push(format!("保存 {name}"));
                self.tabs[self.active].edit.readonly = false;
                if self.saving_all {
                    self.save_all();
                }
            }
            Err(e) => self.error = format!("保存失敗 {name} — {e}"),
        }
    }
    fn save_all(&mut self) {
        self.saving_all = false;
        for i in 0..self.tabs.len() {
            let doc = &mut self.tabs[i].doc;
            if !doc.dirty() {
                continue;
            }
            let Some(path) = doc.path().map(PathBuf::from) else {
                self.switch(i);
                self.saving_all = true;
                self.ask(Action::SaveAs);
                return;
            };
            if let Err(e) = doc.save(path.clone()) {
                self.switch(i);
                self.error = e.to_string();
                return;
            }
            self.remember_file(&path);
        }
        self.error.clear();
    }
    fn ask(&mut self, action: Action) {
        #[cfg(windows)]
        if !cfg!(test) && matches!(action, Action::Open | Action::SaveAs) {
            let doc = &self.tabs[self.active].doc;
            let initial = doc
                .path()
                .and_then(|p| p.parent())
                .filter(|p| p.is_dir())
                .map(PathBuf::from)
                .or_else(|| self.recent.directory.clone().filter(|p| p.is_dir()))
                .or_else(|| std::env::current_dir().ok());
            let selected = if action == Action::Open {
                windows_dialog::open(initial)
            } else {
                windows_dialog::save(
                    initial,
                    doc.path()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str()),
                )
            };
            match selected {
                Ok(Some(path)) if action == Action::Open => self.open(path),
                Ok(Some(path)) => self.write(path),
                Ok(None) => {}
                Err(error) => self.error = error,
            }
            return;
        }
        #[cfg(target_os = "linux")]
        if !cfg!(test) && matches!(action, Action::Open | Action::SaveAs) {
            let doc = &self.tabs[self.active].doc;
            let initial = doc
                .path()
                .and_then(|p| p.parent())
                .filter(|p| p.is_dir())
                .map(PathBuf::from)
                .or_else(|| self.recent.directory.clone().filter(|p| p.is_dir()))
                .or_else(|| std::env::current_dir().ok());
            let mut picker = rfd::FileDialog::new();
            if let Some(directory) = initial {
                picker = picker.set_directory(directory);
            }
            picker = picker
                .add_filter("すべてのファイル", &["*"])
                .add_filter("テキスト", &["txt"])
                .add_filter("Markdown", &["md", "markdown"]);
            let selected = if action == Action::Open {
                picker.pick_file()
            } else {
                if let Some(name) = doc.path().and_then(|p| p.file_name()) {
                    picker = picker.set_file_name(name.to_string_lossy());
                }
                picker.save_file()
            };
            if let Some(path) = selected {
                if action == Action::Open {
                    self.open(path);
                } else {
                    self.write(path);
                }
            }
            return;
        }
        self.input.clear();
        self.error.clear();
        if matches!(action, Action::Open | Action::SaveAs) {
            let doc = &self.tabs[self.active].doc;
            let directory = doc
                .path()
                .and_then(|p| p.parent())
                .filter(|p| p.is_dir())
                .map(PathBuf::from)
                .or_else(|| self.recent.directory.clone().filter(|p| p.is_dir()))
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| ".".into()));
            if action == Action::SaveAs {
                self.input = doc
                    .path()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
            }
            self.browser = file_browser::Browser::new(directory.clone());
            if let Err(e) = self.browser.navigate(directory) {
                self.error = e
            }
        }
        self.focus = true;
        self.dialog = Some(action);
    }
    fn request(&mut self, action: Action, ctx: &Context) {
        match action {
            Action::New => self.run(action, ctx),
            Action::Save => self.run(action, ctx),
            _ => self.ask(action),
        }
    }
    fn run(&mut self, action: Action, ctx: &Context) {
        match action {
            Action::New => self.add(Document::default()),
            Action::Open => self.open(self.browser.resolve(&self.input)),
            Action::Save => match self.tabs[self.active].doc.path() {
                Some(path) => self.write(path.to_owned()),
                None => self.ask(Action::SaveAs),
            },
            Action::SaveAs if self.browser.resolve(&self.input).exists() => {
                self.focus = true;
                self.dialog = Some(Action::Overwrite)
            }
            Action::SaveAs | Action::Overwrite => self.write(self.browser.resolve(&self.input)),
            Action::Close => self.remove_active(),
            Action::Quit => {
                self.closing = true;
                self.dialog = None;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}
impl eframe::App for Editor {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested())
            && self.tabs.iter().any(|t| t.doc.dirty())
            && !self.closing
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.saving_all = false;
            self.tools.window = None;
            self.ask(Action::Quit);
        }
        self.draw(ctx);
    }
}
impl Editor {
    fn window_title(&self) -> String {
        let tab = &self.tabs[self.active];
        let mut name = tab
            .doc
            .path()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                if tab.id == 0 {
                    "Untitled".into()
                } else {
                    format!("Untitled {}", tab.id)
                }
            });
        if self.preferences.title_full_path_duplicates && tab.doc.path().is_some() {
            let basename = tab
                .doc
                .path()
                .and_then(|p| p.file_name())
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let duplicates = self
                .tabs
                .iter()
                .filter(|other| {
                    other
                        .doc
                        .path()
                        .and_then(|p| p.file_name())
                        .is_some_and(|p| p.to_string_lossy() == basename)
                })
                .count()
                > 1;
            if duplicates {
                name = tab.doc.path().unwrap().display().to_string();
            }
        }
        if self.preferences.title_modified && tab.doc.dirty() {
            name.push('*');
        }
        if self.preferences.title_version {
            name.push_str(&format!(" v{}", env!("CARGO_PKG_VERSION")));
        }
        if self.preferences.title_encoding {
            name.push_str(&format!(" [{}]", tab.doc.encoding.label()));
        }
        if self.preferences.title_line_ending {
            name.push_str(if tab.doc.crlf { " [CRLF]" } else { " [LF]" });
        }
        format!("{name} - OpenViVi")
    }

    fn resize_edges(ctx: &Context) {
        use eframe::egui::*;
        let rect = ctx.input(|i| i.screen_rect());
        let pointer = ctx.input(|i| i.pointer.clone());
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            return;
        }
        let Some(pos) = pointer.interact_pos() else {
            return;
        };
        // Use a generous logical-pixel hit strip so the borderless window is
        // still easy to resize on high-DPI displays and with small pointers.
        let direction = resize_direction(pos, rect, 14.);
        if let Some(direction) = direction {
            let cursor = match direction {
                ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
                ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
                ResizeDirection::West | ResizeDirection::East => CursorIcon::ResizeHorizontal,
                ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
            };
            ctx.set_cursor_icon(cursor);
            if pointer.primary_pressed() {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
            }
        }
    }

    fn title_bar(&mut self, ctx: &Context) {
        use eframe::egui::*;
        TopBottomPanel::top("custom-title-bar")
            .exact_height(48.)
            .frame(Frame::NONE.fill(Color32::from_rgb(238, 238, 238)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let icon_texture = ui.ctx().load_texture(
                        "openvivi-title-icon",
                        ColorImage::from_rgba_unmultiplied(
                            [32, 32],
                            &eframe::icon_data::from_png_bytes(include_bytes!(
                                "../assets/openvivi-icon.png"
                            ))
                            .unwrap()
                            .rgba,
                        ),
                        TextureOptions::LINEAR,
                    );
                    let icon = ui.add(Image::new((icon_texture.id(), vec2(28., 28.))));
                    icon.on_hover_text("OpenViVi");
                    let drag_space = ui.available_width() - 150.;
                    let title = ui.add_sized(
                        [drag_space.max(0.), 44.],
                        Label::new(RichText::new(self.window_title()).size(22.)).truncate(),
                    );
                    if title.double_clicked() {
                        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                        ui.ctx()
                            .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                    } else if title.drag_started() {
                        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    if ui
                        .add_sized([42., 42.], Button::new(RichText::new("—").size(24.)))
                        .clicked()
                    {
                        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                    if ui
                        .add_sized(
                            [42., 42.],
                            Button::new(RichText::new(if maximized { "❐" } else { "□" }).size(22.)),
                        )
                        .clicked()
                    {
                        ui.ctx()
                            .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
                    }
                    if ui
                        .add_sized(
                            [48., 42.],
                            Button::new(RichText::new("×").size(28.))
                                .fill(Color32::from_rgb(220, 70, 70))
                                .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                    }
                });
            });
    }

    fn draw(&mut self, ctx: &Context) {
        self.settings_ui(ctx);
        self.encoding_retry_ui(ctx);
        self.ime_trace_start(ctx);
        ctx.send_viewport_cmd(ViewportCommand::Title(self.window_title()));
        Self::resize_edges(ctx);
        self.title_bar(ctx);
        self.agent.show(ctx, &mut self.tabs[self.active]);
        if self.agent.input_focused {
            ctx.input_mut(|input| {
                input.events.retain(|event| {
                    !matches!(
                        event,
                        eframe::egui::Event::Text(_)
                            | eframe::egui::Event::Paste(_)
                            | eframe::egui::Event::Ime(_)
                            | eframe::egui::Event::Cut
                            | eframe::egui::Event::Copy
                            | eframe::egui::Event::Key { .. }
                    )
                });
            });
        }
        if self.vi.active() && !self.agent.input_focused {
            self.vi_line_events(ctx);
        }
        self.markdown_keys(ctx);
        self.menu_bar(ctx);
        if !self.blocked() && self.tools.play.is_none() {
            self.tab_keys(ctx);
        }
        self.toolbar(ctx);
        self.tab_bar(ctx);
        if !self.blocked() && !self.tabs[self.active].markdown.focused && !self.agent.input_focused
        {
            self.input_events(ctx)
        } else {
            self.tabs[self.active].ime = Default::default();
        }
        self.vi_bar(ctx);
        self.status(ctx);
        self.panel(ctx);
        if !self.markdown_panel(ctx) {
            self.body(ctx);
        }
        let _ = self.show_dialog(ctx);
        self.tools_window(ctx);
        self.ime_trace_end(ctx);
        if !self.error.is_empty() && self.tools.log.last() != Some(&self.error) {
            self.tools.log.push(self.error.clone())
        }
    }

    fn settings_ui(&mut self, ctx: &Context) {
        use eframe::egui::*;
        let Some(mut draft) = self.settings_draft.clone() else {
            return;
        };
        let mut open = true;
        let mut apply = false;
        let mut close = false;
        Window::new("環境設定")
            .id(Id::new("environment-settings"))
            .collapsible(false)
            .resizable(true)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.heading("表示・フォント");
                ui.checkbox(&mut draft.line_numbers, "行番号を表示");
                ui.checkbox(&mut draft.title_modified, "タイトルに変更印を表示");
                ui.checkbox(&mut draft.title_version, "タイトルにバージョンを表示");
                ui.checkbox(&mut draft.title_encoding, "タイトルに保存文字コードを表示");
                ui.checkbox(&mut draft.title_line_ending, "タイトルに改行コードを表示");
                ui.checkbox(
                    &mut draft.title_full_path_duplicates,
                    "同名ファイルにフルパスを表示",
                );
                ui.separator();
                ui.heading("新規文書・保存");
                ComboBox::from_label("保存文字コード")
                    .selected_text(draft.new_encoding.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut draft.new_encoding,
                            crate::document::Encoding::Utf8,
                            "UTF-8",
                        );
                        ui.selectable_value(
                            &mut draft.new_encoding,
                            crate::document::Encoding::Utf8Bom,
                            "UTF-8 BOM",
                        );
                        ui.selectable_value(
                            &mut draft.new_encoding,
                            crate::document::Encoding::ShiftJis,
                            "Shift_JIS",
                        );
                    });
                ComboBox::from_label("改行形式")
                    .selected_text(match draft.new_line_ending {
                        settings::NewLineEnding::Os => "OS標準",
                        settings::NewLineEnding::Lf => "LF",
                        settings::NewLineEnding::Crlf => "CRLF",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut draft.new_line_ending,
                            settings::NewLineEnding::Os,
                            "OS標準",
                        );
                        ui.selectable_value(
                            &mut draft.new_line_ending,
                            settings::NewLineEnding::Lf,
                            "LF",
                        );
                        ui.selectable_value(
                            &mut draft.new_line_ending,
                            settings::NewLineEnding::Crlf,
                            "CRLF",
                        );
                    });
                ui.horizontal(|ui| {
                    if ui.button("既定値に戻す").clicked() {
                        draft = settings::Preferences::default();
                    }
                    if ui.button("適用").clicked() {
                        apply = true;
                    }
                    if ui.button("OK").clicked() {
                        apply = true;
                        close = true;
                    }
                    if ui.button("キャンセル").clicked() {
                        close = true;
                    }
                });
            });
        self.settings_draft = Some(draft.clone());
        if apply {
            match self.settings_store.save(&draft) {
                Ok(()) => {
                    draft.apply(self);
                    self.settings_draft = Some(draft);
                    self.error.clear();
                }
                Err(error) => self.error = format!("設定保存失敗 — {error}"),
            }
        }
        if !open || close {
            self.settings_draft = None;
        }
    }

    fn encoding_retry_ui(&mut self, ctx: &Context) {
        use eframe::egui::*;
        let Some(path) = self.encoding_retry.clone() else {
            return;
        };
        let mut open = true;
        let mut choice = None;
        Window::new("文字コードを選択")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(format!(
                    "{} を開く文字コードを選択してください",
                    path.display()
                ));
                if ui.button("UTF-8で開き直す").clicked() {
                    choice = Some(crate::document::Encoding::Utf8);
                }
                if ui.button("Shift_JISで開き直す").clicked() {
                    choice = Some(crate::document::Encoding::ShiftJis);
                }
                if ui.button("キャンセル").clicked() {
                    choice = Some(crate::document::Encoding::Utf8Bom);
                }
            });
        if let Some(encoding) = choice {
            self.encoding_retry = None;
            if encoding != crate::document::Encoding::Utf8Bom {
                match Document::load_with_encoding(&path, encoding) {
                    Ok(doc) => self.add(doc),
                    Err(error) => self.error = format!("読込失敗 {} — {error}", path.display()),
                }
            }
        } else if !open {
            self.encoding_retry = None;
        }
    }
}

fn resize_direction(
    pos: eframe::egui::Pos2,
    rect: eframe::egui::Rect,
    edge: f32,
) -> Option<eframe::egui::ResizeDirection> {
    use eframe::egui::ResizeDirection::*;
    let west = pos.x <= rect.left() + edge;
    let east = pos.x >= rect.right() - edge;
    let north = pos.y <= rect.top() + edge;
    let south = pos.y >= rect.bottom() - edge;
    match (north, south, west, east) {
        (true, _, true, _) => Some(NorthWest),
        (true, _, _, true) => Some(NorthEast),
        (_, true, true, _) => Some(SouthWest),
        (_, true, _, true) => Some(SouthEast),
        (true, _, _, _) => Some(North),
        (_, true, _, _) => Some(South),
        (_, _, true, _) => Some(West),
        (_, _, _, true) => Some(East),
        _ => None,
    }
}
