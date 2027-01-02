use super::{Action, Editor, Mode, edit::Snapshot, printing::Printing, search::Search};
use eframe::egui::*;
#[derive(Default)]
pub struct Tools {
    pub window: Option<usize>,
    pub search: Search,
    pub log: Vec<String>,
    pub print: Printing,
    pub menu: Option<usize>,
    pub highlight: usize,
    pub anchor: Pos2,
    pub block: bool,
    pub file_list: Option<super::file_menu::FileList>,
    pub file_list_index: usize,
    pub file_list_reveal: bool,
    pub file_list_anchor: Pos2,
    pub recording: bool,
    steps: Vec<Step>,
    pub play: Option<(usize, Snapshot, usize)>,
    clipboard: Option<arboard::Clipboard>,
}
#[derive(Clone)]
enum Step {
    Events(Vec<Event>),
    Format(usize),
}
impl Tools {
    fn clipboard(&mut self) -> Result<&mut arboard::Clipboard, arboard::Error> {
        if self.clipboard.is_none() {
            self.clipboard = Some(arboard::Clipboard::new()?);
        }
        Ok(self.clipboard.as_mut().unwrap())
    }
}
impl Editor {
    pub(super) fn blocked(&self) -> bool {
        self.dialog.is_some()
            || self.tools.window.is_some()
            || self.color_settings_open
            || self.tools.block
            || self.vi.active()
            || self.settings_draft.is_some()
    }
    pub(super) fn checked(&self, id: usize) -> bool {
        let e = &self.tabs[self.active].edit;
        match id {
            47 => self.tabs[self.active]
                .doc
                .path()
                .is_some_and(|path| self.recent.is_pinned(path)),
            42 => self.tabs[self.active].markdown.open,
            48 => self.agent.open,
            13 => self.tools.recording,
            20 | 34 => self.tools.search.panel == id,
            24 => e.table,
            25 => e.rect,
            27 => e.readonly,
            _ => false,
        }
    }
    pub(super) fn enabled(&self, id: usize) -> bool {
        let t = &self.tabs[self.active];
        if self.color_settings_open || self.settings_draft.is_some() {
            return false;
        }
        let edit = !t.locked();
        let insert = t.mode == Mode::Insert;
        if self.tools.play.is_some() {
            return false;
        }
        if t.edit.table && matches!(id,5..=12|14..=19|25..=26|28..=31|38) {
            return false;
        }
        match id {
            42 => self.markdown_enabled(),
            48 => true,
            49 => true,
            50 | 51 => true,
            24 if t.markdown.open => false,
            47 => t.doc.path().is_some(),
            45 | 46 => true,
            1000.. => self.recent.pinned.get(id - 1000).is_some(),
            44 => !self.recent.files.is_empty(),
            100..=109 => self.recent.files.get(id - 100).is_some(),
            3 => !t.edit.readonly,
            4 => !self.tabs.iter().any(|t| t.edit.readonly && t.doc.dirty()),
            5 => edit && insert && t.selected,
            6 => insert && t.selected,
            7 | 26 => insert && edit,
            8 => edit && insert && !t.edit.undo.is_empty(),
            9 => edit && insert && !t.edit.redo.is_empty(),
            10..=12 | 18 | 31 => edit,
            13 => edit || self.tools.recording,
            14 => edit && !self.tools.recording && !self.tools.steps.is_empty(),
            16 | 17 => !self.tools.search.query.is_empty(),
            21..=23 => self.tools.search.available(id),
            28 => edit && t.line_range().start > 0,
            29 => edit && t.line_range().end <= t.doc.text.matches('\n').count(),
            30 => {
                let rows = t.line_range();
                edit && t
                    .doc
                    .text
                    .split('\n')
                    .enumerate()
                    .any(|(i, l)| rows.contains(&i) && l.starts_with([' ', '\t']))
            }
            40 | 41 => self.tabs.len() > 1,
            _ => true,
        }
    }
    pub(super) fn command(&mut self, ctx: &Context, id: usize) {
        if !self.enabled(id)
            || self.dialog.is_some()
            || self.tools.window.is_some()
            || self.color_settings_open
            || self.settings_draft.is_some()
            || self.vi.active()
        {
            return;
        }
        self.error.clear();
        let t = &mut self.tabs[self.active];
        match id {
            1 => self.request(Action::New, ctx),
            2 => self.request(Action::Open, ctx),
            3 => self.run(Action::Save, ctx),
            4 => self.save_all(),
            5 | 6 => {
                let ranges = if t.edit.rect {
                    t.blocks()
                } else {
                    vec![t.edit.selection.clone()]
                };
                let text = ranges
                    .iter()
                    .map(|r| &t.doc.text[r.clone()])
                    .collect::<Vec<_>>()
                    .join("\n");
                if let Err(err) = self.tools.clipboard().and_then(|c| c.set_text(text)) {
                    self.error = format!("コピーできませんでした — {err}");
                    return;
                }
                if id == 5 {
                    let mut text = t.doc.text.clone();
                    let at = ranges[0].start;
                    for r in ranges.into_iter().rev() {
                        text.replace_range(r, "");
                    }
                    t.change(ctx, text, at..at)
                }
            }
            7 | 26 => match self.tools.clipboard().and_then(|c| c.get_text()) {
                Ok(text) if !text.is_empty() => {
                    let text = text.replace("\r\n", "\n");
                    if id == 26 {
                        t.paste_columns(ctx, &text)
                    } else {
                        let r = t.edit.selection.clone();
                        let at = r.start + text.len();
                        let mut value = t.doc.text.clone();
                        value.replace_range(r, &text);
                        t.change(ctx, value, at..at)
                    }
                }
                _ => self.error = "貼り付けるテキストがありません".into(),
            },
            8 | 9 => t.history(ctx, id == 9),
            10..=12 | 28..=31 => {
                if self.tools.recording {
                    self.tools.steps.push(Step::Format(id))
                }
                t.lines_command_with(
                    ctx,
                    id,
                    usize::from(self.preferences.alignment_width),
                    usize::from(self.preferences.indent_width),
                    usize::from(self.preferences.tab_width),
                )
            }
            13 => {
                self.tools.recording = !self.tools.recording;
                if self.tools.recording {
                    self.tools.steps.clear()
                }
            }
            14 => self.tools.play = Some((0, t.snapshot(), t.edit.undo.len())),
            15 | 18 | 19 => self.start_search(id),
            16 | 17 => {
                if let Err(e) = self.tools.search.locate(t, ctx, id == 17) {
                    self.error = e
                }
            }
            20..=23 | 34 => self.results(id, ctx),
            24 => {
                t.edit.table = !t.edit.table;
                if !t.edit.table {
                    t.select(ctx, t.edit.selection.clone())
                }
            }
            25 => t.edit.rect = !t.edit.rect,
            27 => t.edit.readonly = !t.edit.readonly,
            32 | 33 => {
                self.tools.print = Printing::new(&t.doc.text, id == 32);
                self.tools.window = Some(id)
            }
            35 => self.tools.window = Some(id),
            36 => self.ask(Action::SaveAs),
            37 => ctx.send_viewport_cmd(ViewportCommand::Close),
            38 => t.select(ctx, 0..t.doc.text.len()),
            39 => self.close_tab(self.active),
            40 | 41 => {
                let n = self.tabs.len();
                self.switch((self.active + if id == 40 { 1 } else { n - 1 }) % n)
            }
            42 => {
                let open = !t.markdown.open;
                let _ = self.set_markdown(open);
            }
            48 => self.agent.toggle_view(),
            49 => {
                self.color_draft = Some(self.preferences.syntax_colors);
                self.color_defined = self.preferences.syntax_colors;
                self.color_settings_open = true;
            }
            50 => {
                self.settings_draft = Some(self.preferences.clone());
                self.settings_integer_draft = Some(
                    super::settings::IntegerDraft::from_preferences(&self.preferences),
                );
            }
            51 => self.tools.window = Some(51),
            47 => {
                if let Some(path) = t.doc.path().map(std::path::PathBuf::from) {
                    self.toggle_file_pin(&path);
                }
            }
            1000.. => {
                if let Some(path) = self.recent.pinned.get(id - 1000).cloned() {
                    self.open(path)
                }
            }
            44 => {
                if let Err(e) = self.recent.clear() {
                    self.tools.log.push(format!("履歴を消去できません — {e}"))
                }
            }
            100..=109 => {
                if let Some(path) = self.recent.files.get(id - 100).cloned() {
                    self.open(path)
                }
            }
            _ => {}
        }
        ctx.request_repaint()
    }
    pub(super) fn input_events(&mut self, ctx: &Context) {
        if self.tools.play.is_none() {
            self.vi_events(ctx);
        }
        let t = &mut self.tabs[self.active];
        if self.tools.play.is_some() {
            let stop = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            let (n, old, len) = self.tools.play.take().unwrap();
            if stop || n >= self.tools.steps.len() || t.locked() {
                t.edit.undo.truncate(len);
                t.remember(old);
                return;
            }
            match self.tools.steps[n].clone() {
                Step::Events(events) => ctx.input_mut(|i| i.events = events),
                Step::Format(id) => t.lines_command_with(
                    ctx,
                    id,
                    usize::from(self.preferences.alignment_width),
                    usize::from(self.preferences.indent_width),
                    usize::from(self.preferences.tab_width),
                ),
            }
            self.tools.play = Some((n + 1, old, len));
            ctx.request_repaint();
            return;
        }

        ctx.input_mut(|i| {
            i.events.retain(|e| {
                if t.locked() {
                    match e {
                        Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Ime(_) => {
                            return false;
                        }
                        Event::Key { key, .. }
                            if !matches!(
                                key,
                                Key::ArrowLeft
                                    | Key::ArrowRight
                                    | Key::ArrowUp
                                    | Key::ArrowDown
                                    | Key::Home
                                    | Key::End
                                    | Key::PageDown
                                    | Key::PageUp
                            ) =>
                        {
                            return false;
                        }
                        _ => {}
                    }
                }
                true
            });
            if self.tools.recording && !t.locked() {
                let events: Vec<_> = i
                    .events
                    .iter()
                    .filter(|e| {
                        matches!(
                            e,
                            Event::Text(_)
                                | Event::Key {
                                    key: Key::ArrowLeft
                                        | Key::ArrowRight
                                        | Key::ArrowUp
                                        | Key::ArrowDown
                                        | Key::Home
                                        | Key::End
                                        | Key::Backspace
                                        | Key::Delete
                                        | Key::Enter
                                        | Key::Tab,
                                    pressed: true,
                                    ..
                                }
                        )
                    })
                    .cloned()
                    .collect();
                if !events.is_empty() {
                    self.tools.steps.push(Step::Events(events))
                }
            }
        });
    }
    pub(super) fn tools_window(&mut self, ctx: &Context) {
        let Some(id) = self.tools.window else { return };
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.tools.window = None;
            return;
        }
        match id {
            15 | 18 | 19 => self.search_window(ctx, id),
            51 => {
                let mut close = false;
                Window::new("文書形式").collapsible(false).show(ctx, |ui| {
                    let t = &mut self.tabs[self.active];
                    ui.label(format!(
                        "読込文字コード: {}",
                        t.doc.read_encoding.map_or("未読込", |e| e.label())
                    ));
                    ui.label(format!("保存文字コード: {}", t.doc.encoding.label()));
                    ui.horizontal(|ui| {
                        for (enc, label) in [
                            (crate::document::Encoding::Utf8, "UTF-8"),
                            (crate::document::Encoding::Utf8Bom, "UTF-8 BOM"),
                            (crate::document::Encoding::ShiftJis, "Shift_JIS"),
                        ] {
                            if ui
                                .add_enabled(
                                    !t.locked(),
                                    Button::new(label).selected(t.doc.encoding == enc),
                                )
                                .clicked()
                            {
                                t.doc.set_encoding(enc);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        for (crlf, label) in [(false, "LF"), (true, "CRLF")] {
                            if ui
                                .add_enabled(
                                    !t.locked(),
                                    Button::new(label).selected(t.doc.crlf == crlf),
                                )
                                .clicked()
                            {
                                t.doc.set_crlf(crlf);
                            }
                        }
                    });
                    if let Some(read) = t.doc.read_encoding {
                        ui.horizontal(|ui| {
                            for (enc, label) in [
                                (crate::document::Encoding::Utf8, "UTF-8で再解釈"),
                                (crate::document::Encoding::ShiftJis, "Shift_JISで再解釈"),
                            ] {
                                if ui
                                    .add_enabled(
                                        !t.doc.dirty(),
                                        Button::new(label).selected(read == enc),
                                    )
                                    .clicked()
                                    && let Err(error) = t.doc.reinterpret(enc)
                                {
                                    self.error = format!("再解釈失敗 — {error}");
                                }
                            }
                        });
                    }
                    if t.doc.mixed_newlines {
                        ui.colored_label(
                            Color32::DARK_RED,
                            "混在改行を検出しました。保存時は選択形式へ統一します。",
                        );
                    }
                    if ui.button("閉じる").clicked() {
                        close = true;
                    }
                });
                if close {
                    self.tools.window = None;
                }
            }
            32 | 33 => {
                if self.tools.print.show(ctx, &mut self.error) {
                    self.tools.window = None
                }
            }
            _ => {
                Window::new("バージョン情報")
                    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                    .collapsible(false)
                    .show(ctx, |ui| {
                        ui.heading("OpenViVi");
                        ui.label(format!(
                            "v{} · {}",
                            env!("CARGO_PKG_VERSION"),
                            std::env::consts::OS
                        ));
                        ui.separator();
                        ui.strong("フォント情報");
                        let report = crate::appearance::font_report(ctx);
                        for font in report.loaded {
                            ui.label(format!(
                                "{} · {} · face {} · weight {}",
                                font.role, font.family, font.index, font.weight
                            ));
                        }
                        for missing in report.missing {
                            ui.label(missing);
                        }
                        ui.label(format!(
                            "UI {} px / Markdown {} px / Code {} px / Source {} px",
                            crate::appearance::ui_size(ctx),
                            crate::appearance::markdown_size(ctx),
                            crate::appearance::code_size(ctx),
                            crate::appearance::SOURCE_SIZE
                        ));
                        if ui.button("閉じる").clicked() {
                            self.tools.window = None
                        }
                    });
            }
        }
    }
}
