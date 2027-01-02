mod commands;
mod edit;
mod ex;
mod ex_address;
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
mod vi_operator;
mod vi_put;
mod vi_repeat;
#[cfg(test)]
mod vi_tests;
mod vi_yank;
mod window;
#[cfg(windows)]
mod windows_dialog;
use tabs::Tab;
mod agent;
mod dialog;
mod ime_trace;
mod input;
#[cfg(test)]
mod tests;
mod toolbar;
mod ui;
use crate::document::Document;
use eframe::egui::{Context, ViewportCommand};
use input::Mode;
use std::path::PathBuf;
#[cfg(test)]
type OpenPicker = dyn FnOnce(Option<PathBuf>) -> Result<Option<PathBuf>, String>;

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
    settings_integer_draft: Option<settings::IntegerDraft>,
    settings_category: usize,
    settings_recovery_confirm: bool,
    settings_history_confirm: bool,
    color_settings_open: bool,
    color_draft: Option<[[eframe::egui::Color32; 7]; 3]>,
    color_defined: [[eframe::egui::Color32; 7]; 3],
    color_language: usize,
    color_category: usize,
    encoding_retry: Option<PathBuf>,
    dialog_generation: u64,
    #[cfg(test)]
    open_picker_override: Option<Box<OpenPicker>>,
}

impl Default for Editor {
    fn default() -> Self {
        let mut settings_store = settings::SettingsStore::new();
        let (preferences, settings_error) = if cfg!(test) {
            (settings::Preferences::default(), String::new())
        } else {
            match settings_store.load() {
                Ok(preferences) => (preferences, settings_store.warnings().join("; ")),
                Err(error) => (settings::Preferences::default(), error.to_string()),
            }
        };
        let mut initial = Tab::default();
        initial.show_line_numbers.0 = preferences.line_numbers;
        initial.display_tab_width = usize::from(preferences.tab_width);
        initial.mode = if preferences.start_normal {
            Mode::Normal
        } else {
            Mode::Insert
        };
        initial.doc.set_new_document_format(
            preferences.new_encoding,
            match preferences.new_line_ending {
                settings::NewLineEnding::Os => cfg!(windows),
                settings::NewLineEnding::Lf => false,
                settings::NewLineEnding::Crlf => true,
            },
        );
        let mut vi = vi::Vi::default();
        vi.magic = preferences.vi_magic;
        let mut tools = commands::Tools::default();
        tools.search.set_defaults(
            preferences.case_sensitive,
            preferences.search_wrap,
            preferences.gui_regex,
            usize::from(preferences.tab_width),
        );
        Self {
            tools,
            recent: Default::default(),
            browser: Default::default(),
            vi,
            file_marks: Default::default(),
            ex_register: None,
            tabs: vec![initial],
            active: 0,
            next_id: 1,
            reveal: true,
            saving_all: false,
            error: settings_error,
            dialog: None,
            input: String::new(),
            focus: false,
            closing: false,
            icons: None,
            md_icon: None,
            codex_icon: None,
            agent: Default::default(),
            color_defined: preferences.syntax_colors,
            preferences,
            settings_store,
            settings_draft: None,
            settings_integer_draft: None,
            settings_category: 0,
            settings_recovery_confirm: false,
            settings_history_confirm: false,
            color_settings_open: false,
            color_draft: None,
            color_language: 0,
            color_category: 0,
            encoding_retry: None,
            dialog_generation: 0,
            #[cfg(test)]
            open_picker_override: None,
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
        self.dialog_generation = self.dialog_generation.wrapping_add(1);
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
        #[cfg(test)]
        if action == Action::Open
            && let Some(picker) = self.open_picker_override.take()
        {
            self.request_with_open_picker(action, ctx, picker);
            return;
        }
        #[cfg(windows)]
        self.request_with_open_picker(action, ctx, windows_dialog::open);
        #[cfg(not(windows))]
        self.request_with_open_picker(action, ctx, |_| Ok(None));
    }
    fn request_with_open_picker(
        &mut self,
        action: Action,
        ctx: &Context,
        picker: impl FnOnce(Option<PathBuf>) -> Result<Option<PathBuf>, String>,
    ) {
        match action {
            Action::New => self.run(action, ctx),
            Action::Save => self.run(action, ctx),
            Action::Open if cfg!(target_os = "windows") => {
                let initial = self.tabs[self.active]
                    .doc
                    .path()
                    .and_then(|path| path.parent())
                    .filter(|path| path.is_dir())
                    .map(PathBuf::from)
                    .or_else(|| self.recent.directory.clone().filter(|path| path.is_dir()))
                    .or_else(|| std::env::current_dir().ok());
                match picker(initial) {
                    Ok(Some(path)) => self.open(path),
                    Ok(None) => {}
                    Err(error) => self.error = error,
                }
            }
            Action::Open => self.ask(Action::Open),
            _ => {
                self.ask(action);
            }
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
        crate::appearance::apply_sizes(ctx, self.preferences.ui_size);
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
        let direction = window::resize_direction(pos, rect, 14.);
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
        self.color_settings_ui(ctx);
        self.encoding_retry_ui(ctx);
        self.ime_trace_start(ctx);
        ctx.send_viewport_cmd(ViewportCommand::Title(self.window_title()));
        Self::resize_edges(ctx);
        self.title_bar(ctx);
        self.agent.show(ctx, &mut self.tabs[self.active]);
        if self.agent.has_pending_change_apply() {
            let original_active = self.tabs.get(self.active).map(|tab| tab.id);
            for (path, kind) in self.agent.selected_change_targets() {
                if self.find_path(&path).is_some() {
                    continue;
                }
                if path.is_file() {
                    match Document::load(&path) {
                        Ok(doc) => {
                            self.remember_file(&path);
                            self.add(doc);
                        }
                        Err(error) => {
                            self.error =
                                format!("差分対象 {} を開けません — {error}", path.display());
                        }
                    }
                } else if matches!(kind.as_str(), "add" | "create")
                    && path.parent().is_some_and(|parent| parent.is_dir())
                {
                    self.add(Document::new_for_path(path.clone()));
                    self.remember_file(&path);
                }
            }
            if let Some(id) = original_active
                && let Some(index) = self.tabs.iter().position(|tab| tab.id == id)
            {
                self.active = index;
            }
            self.agent.apply_selected_changes(ctx, &mut self.tabs);
        }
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
}
