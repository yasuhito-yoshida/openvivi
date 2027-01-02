use super::{Action, Document, Editor, Mode, Register};
use eframe::egui::*;
use std::path::Path;

#[derive(Default)]
pub(super) struct Tab {
    pub doc: Document,
    pub edit: super::edit::Editing,
    pub markdown: super::markdown::Markdown,
    pub id: u64,
    pub mode: Mode,
    pub ime: super::input::Composition,
    pub insertion: Option<super::input::InsertSession>,
    pub operator_change_insert: bool,
    pub show_line_numbers: LineNumberOption,
    pub selected: bool,
    pub position: (usize, usize),
    pub last_scroll: Vec2,
    pub restore_scroll: Option<Vec2>,
    pub marks: std::collections::HashMap<char, usize>,
    pub last_change: Option<NormalChange>,
    pub source_mode: SourceMode,
    pub display_tab_width: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SourceMode {
    #[default]
    Auto,
    None,
    C,
    Python,
    Bash,
}

impl SourceMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "自動",
            Self::None => "なし",
            Self::C => "C",
            Self::Python => "Python",
            Self::Bash => "Bash",
        }
    }
    pub fn override_name(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::None => Some("none"),
            Self::C => Some("c"),
            Self::Python => Some("python"),
            Self::Bash => Some("bash"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct LineNumberOption(pub bool);

impl Default for LineNumberOption {
    fn default() -> Self {
        Self(true)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum NormalChange {
    Delete {
        count: usize,
    },
    Put {
        before: bool,
        count: usize,
        register: Register,
    },
    Operator {
        kind: super::vi::OperatorKind,
        motion: char,
        count: usize,
        inserted: String,
    },
}
impl Tab {
    pub fn effective_tab_width(&self) -> usize {
        if self.display_tab_width == 0 {
            4
        } else {
            self.display_tab_width
        }
    }

    fn name(&self) -> String {
        if let Some(name) = self.doc.path().and_then(Path::file_name) {
            name.to_string_lossy().into_owned()
        } else if self.id == 0 {
            "Untitled".into()
        } else {
            format!("Untitled {}", self.id)
        }
    }
    pub fn description(&self) -> String {
        self.doc
            .path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| self.name())
    }
}
impl Editor {
    pub(super) fn find_path(&self, path: &Path) -> Option<usize> {
        let key = path.canonicalize().unwrap_or_else(|_| path.to_owned());
        self.tabs.iter().position(|tab| {
            tab.doc
                .path()
                .is_some_and(|p| p == path || p.canonicalize().is_ok_and(|x| x == key))
        })
    }
    pub(super) fn switch(&mut self, index: usize) {
        if index != self.active {
            self.vi.mark_wait = None;
            self.vi.yank_wait = None;
            self.vi.normal_count = None;
            self.vi.operator_wait = None;
        }
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.ime = Default::default();
        }
        self.active = index;
        self.reveal = true;
        self.error.clear();
    }
    pub(super) fn add(&mut self, doc: Document) {
        let mut tab = Tab {
            doc,
            id: self.next_id,
            ..Default::default()
        };
        tab.show_line_numbers.0 = self.preferences.line_numbers;
        tab.display_tab_width = usize::from(self.preferences.tab_width);
        tab.mode = if self.preferences.start_normal {
            Mode::Normal
        } else {
            Mode::Insert
        };
        if tab
            .doc
            .path()
            .and_then(Path::extension)
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")
            })
        {
            tab.markdown.open = self.preferences.markdown_open_on_file_open;
        }
        if tab.doc.path().is_none() && !tab.doc.dirty() {
            tab.doc.set_new_document_format(
                self.preferences.new_encoding,
                match self.preferences.new_line_ending {
                    super::settings::NewLineEnding::Os => cfg!(windows),
                    super::settings::NewLineEnding::Lf => false,
                    super::settings::NewLineEnding::Crlf => true,
                },
            );
        }
        self.tabs.push(tab);
        self.next_id += 1;
        self.dialog = None;
        self.switch(self.tabs.len() - 1);
    }
    pub(super) fn remove_active(&mut self) {
        self.sync_file_marks(self.active);
        self.tabs.remove(self.active);
        self.dialog = None;
        if self.tabs.is_empty() {
            self.add(Document::default())
        } else {
            self.switch(self.active.min(self.tabs.len() - 1))
        }
    }
    pub(super) fn close_tab(&mut self, index: usize) {
        let previous = self.active;
        self.switch(index);
        if self.tabs[index].doc.dirty() {
            self.ask(Action::Close)
        } else {
            self.remove_active();
            if previous != index {
                self.switch(previous - usize::from(index < previous));
            }
        }
    }
    pub(super) fn tab_keys(&mut self, ctx: &Context) {
        if self.blocked() || self.tools.play.is_some() {
            return;
        }
        let cmd = Modifiers::COMMAND;
        let n = self.tabs.len();
        if ctx.input_mut(|i| i.consume_key(cmd, Key::W)) {
            self.close_tab(self.active)
        } else if ctx.input_mut(|i| i.consume_key(cmd | Modifiers::SHIFT, Key::Tab)) {
            self.switch((self.active + n - 1) % n)
        } else if ctx.input_mut(|i| i.consume_key(cmd, Key::Tab)) {
            self.switch((self.active + 1) % n)
        }
        for file in ctx.input(|i| i.raw.dropped_files.clone()) {
            if self.dialog.is_none()
                && let Some(p) = file.path
            {
                self.open(p)
            }
        }
    }
    pub(super) fn tab_bar(&mut self, ctx: &Context) {
        let mut select = None;
        let mut close = None;
        let mut new = false;
        TopBottomPanel::top("tabs")
            .exact_height(crate::appearance::row_height(ctx).max(36.))
            .frame(Frame::NONE.fill(Color32::from_gray(136)))
            .show(ctx, |ui| {
                if self.blocked() || self.tools.play.is_some() {
                    ui.disable()
                }
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    new = ui
                        .button(RichText::new("+").size(18.))
                        .on_hover_text("新規作成 Ctrl+N")
                        .clicked();
                    ScrollArea::horizontal()
                        .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (i, t) in self.tabs.iter().enumerate() {
                                    let title = format!(
                                        "{}{}",
                                        if t.edit.readonly {
                                            if t.doc.dirty() {
                                                "* [読取専用] "
                                            } else {
                                                "[読取専用] "
                                            }
                                        } else if t.doc.dirty() {
                                            "* "
                                        } else {
                                            ""
                                        },
                                        t.name()
                                    );
                                    let font =
                                        FontId::proportional(crate::appearance::ui_size(ctx));
                                    let width = ui
                                        .fonts(|f| {
                                            f.layout_no_wrap(
                                                title.clone(),
                                                font.clone(),
                                                Color32::BLACK,
                                            )
                                            .size()
                                            .x + 42.
                                        })
                                        .clamp(100., 230.);
                                    let (_, r) = ui.allocate_space(vec2(
                                        width,
                                        crate::appearance::row_height(ctx),
                                    ));
                                    let x =
                                        Rect::from_min_max(pos2(r.right() - 23., r.top()), r.max);
                                    let body = Rect::from_min_max(r.min, x.left_bottom());
                                    let response = ui
                                        .interact(body, ui.id().with(("tab", t.id)), Sense::click())
                                        .on_hover_text(t.description());
                                    let cross = ui
                                        .interact(x, ui.id().with(("close", t.id)), Sense::click())
                                        .on_hover_text("閉じる");
                                    if response.clicked() {
                                        select = Some(i)
                                    }
                                    if cross.clicked() || response.middle_clicked() {
                                        close = Some(i)
                                    }
                                    if i == self.active && self.reveal {
                                        ui.scroll_to_rect(r, None)
                                    }
                                    ui.painter().rect_filled(
                                        r,
                                        2.,
                                        Color32::from_gray(if i == self.active {
                                            255
                                        } else if response.hovered() {
                                            232
                                        } else {
                                            202
                                        }),
                                    );
                                    ui.painter().with_clip_rect(body).text(
                                        body.left_center() + vec2(8., 0.),
                                        Align2::LEFT_CENTER,
                                        title,
                                        font,
                                        Color32::BLACK,
                                    );
                                    if cross.hovered() {
                                        ui.painter().rect_filled(
                                            x,
                                            2.,
                                            Color32::from_rgb(255, 191, 180),
                                        );
                                    }
                                    ui.painter().text(
                                        x.center(),
                                        Align2::CENTER_CENTER,
                                        "×",
                                        FontId::proportional(17.),
                                        Color32::BLACK,
                                    );
                                }
                            });
                        });
                });
            });
        self.reveal = false;
        if new {
            self.add(Document::default())
        } else if let Some(i) = close {
            self.close_tab(i)
        } else if let Some(i) = select {
            self.switch(i)
        }
    }
}
