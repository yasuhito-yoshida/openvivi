mod commands;
mod edit;
mod ex;
mod file_browser;
mod file_menu;
mod markdown;
mod menu;
mod printing;
mod recent;
mod romaji;
mod search;
mod substitute;
mod tabs;
mod vi;
#[cfg(test)]
mod vi_tests;
use tabs::Tab;
mod dialog;
mod input;
#[cfg(test)]
mod tests;
mod toolbar;
mod ui;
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

pub(crate) struct Editor {
    tools: commands::Tools,
    recent: recent::Recent,
    browser: file_browser::Browser,
    vi: vi::Vi,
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
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            tools: Default::default(),
            recent: Default::default(),
            browser: Default::default(),
            vi: Default::default(),
            tabs: vec![Tab::default()],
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
        match self.tabs[self.active].doc.save(path) {
            Ok(()) => {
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
    fn draw(&mut self, ctx: &Context) {
        if self.vi.active() {
            self.vi_line_events(ctx);
        }
        self.markdown_keys(ctx);
        self.menu_bar(ctx);
        if !self.blocked() && self.tools.play.is_none() {
            self.tab_keys(ctx);
        }
        self.toolbar(ctx);
        self.tab_bar(ctx);
        if !self.blocked() && !self.tabs[self.active].markdown.focused {
            self.input_events(ctx)
        }
        self.vi_bar(ctx);
        self.status(ctx);
        self.panel(ctx);
        if !self.markdown_panel(ctx) {
            self.body(ctx);
        }
        let _ = self.show_dialog(ctx);
        self.tools_window(ctx);
        if !self.error.is_empty() && self.tools.log.last() != Some(&self.error) {
            self.tools.log.push(self.error.clone())
        }
    }
}
