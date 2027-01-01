use super::romaji::romaji_pattern;
use super::{
    Editor, Mode,
    edit::Snapshot,
    input::{bounds, next, prev},
    substitute::{self, Plan},
};
use eframe::egui::*;
use std::ops::Range;

pub struct Line {
    pub kind: char,
    pub text: String,
    pub origin: Range<usize>,
    scroll: Vec2,
    cursor: usize,
    history: Option<usize>,
    prefix: String,
    pub romaji: bool,
}
pub(super) struct Confirmation {
    pub plan: Plan,
    pub index: usize,
    pub shift: isize,
    pub old: Snapshot,
    pub undo: usize,
    pub count: usize,
}
pub struct Vi {
    pub line: Option<Line>,
    pub confirm: Option<Confirmation>,
    history: Vec<(char, String)>,
    pub pending_g: bool,
    query: String,
    back: bool,
    pub magic: bool,
    pub mark_wait: Option<MarkWait>,
    pub yank_wait: Option<YankWait>,
    pub normal_count: Option<String>,
    pub operator_wait: Option<OperatorWait>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OperatorKind {
    Delete,
    Change,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OperatorWait {
    pub kind: OperatorKind,
    pub count: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum YankWait {
    Count(String),
    Confirm(usize),
    Invalid,
    InvalidY,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkWait {
    Set,
    Line,
    Exact,
}
impl Default for Vi {
    fn default() -> Self {
        Self {
            line: None,
            confirm: None,
            history: vec![],
            pending_g: false,
            query: String::new(),
            back: false,
            magic: true,
            mark_wait: None,
            yank_wait: None,
            normal_count: None,
            operator_wait: None,
        }
    }
}
impl Vi {
    pub fn active(&self) -> bool {
        self.line.is_some() || self.confirm.is_some()
    }
}
impl Editor {
    pub(super) fn begin_vi_line(&mut self, ctx: &Context, kind: char, romaji: bool) {
        self.tools.recording = false;
        self.error.clear();
        let t = &self.tabs[self.active];
        self.vi.line = Some(Line {
            kind,
            text: String::new(),
            cursor: 0,
            history: None,
            prefix: String::new(),
            origin: t.edit.selection.clone(),
            scroll: t.last_scroll,
            romaji,
        });
        // Focus belongs to the command bar until it is dismissed.
        ctx.memory_mut(|m| m.surrender_focus(Id::new(("doc", t.id))));
    }
    pub(super) fn vi_line_events(&mut self, ctx: &Context) {
        let events = ctx.input_mut(|i| std::mem::take(&mut i.events));
        for e in events {
            if self.vi.active() {
                if matches!(&e,Event::Text(s) if s==":"&&ctx.input(|i|i.modifiers.ctrl)) {
                    continue;
                }
                self.vi_event(ctx, e)
            }
        }
    }
    pub(super) fn vi_event(&mut self, ctx: &Context, event: Event) {
        if self.vi.confirm.is_some() {
            match event {
                Event::Text(s) => {
                    for c in s.chars() {
                        if matches!(c, 'y' | 'n') {
                            self.confirm_replace(ctx, c)
                        }
                    }
                }
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                } => self.finish_confirmation(ctx),
                Event::Key {
                    key: Key::C,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.ctrl => self.finish_confirmation(ctx),
                _ => {}
            }
            return;
        }
        let Some(line) = &mut self.vi.line else {
            return;
        };
        let mut changed = false;
        let mut action = 0;
        match event {
            Event::Text(text) | Event::Paste(text) | Event::Ime(ImeEvent::Commit(text)) => {
                line.text.insert_str(line.cursor, &text);
                line.cursor += text.len();
                line.history = None;
                changed = true
            }
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => match key {
                Key::Escape => action = 1,
                Key::C if modifiers.ctrl => action = 1,
                Key::Enter => action = 2,
                Key::ArrowLeft => line.cursor = prev(&line.text, line.cursor),
                Key::ArrowRight => line.cursor = next(&line.text, line.cursor),
                Key::Home => line.cursor = 0,
                Key::End => line.cursor = line.text.len(),
                Key::Backspace => {
                    if line.cursor > 0 {
                        let p = prev(&line.text, line.cursor);
                        line.text.replace_range(p..line.cursor, "");
                        line.cursor = p;
                        changed = true
                    } else if line.text.is_empty() {
                        action = 1
                    }
                }
                Key::Delete => {
                    let n = next(&line.text, line.cursor);
                    line.text.replace_range(line.cursor..n, "");
                    changed = true
                }
                Key::ArrowUp | Key::ArrowDown => {
                    if line.history.is_none() {
                        line.prefix = line.text.clone()
                    }
                    let matches = self
                        .vi
                        .history
                        .iter()
                        .enumerate()
                        .filter(|(_, h)| h.0 == line.kind && h.1.starts_with(&line.prefix))
                        .map(|(i, _)| i)
                        .collect::<Vec<_>>();
                    let candidate = if key == Key::ArrowUp {
                        matches
                            .into_iter()
                            .rev()
                            .find(|&i| line.history.is_none_or(|h| i < h))
                    } else {
                        matches
                            .into_iter()
                            .find(|&i| line.history.is_some_and(|h| i > h))
                    };
                    if let Some(index) = candidate {
                        line.text = self.vi.history[index].1.clone();
                        line.history = Some(index)
                    } else if key == Key::ArrowDown {
                        line.text = line.prefix.clone();
                        line.history = None;
                    }
                    line.cursor = line.text.len();
                    changed = true;
                }
                _ => {}
            },
            _ => {}
        }
        if changed && self.vi.line.as_ref().is_some_and(|l| l.kind != ':') {
            self.incremental(ctx)
        }
        if action == 1 {
            let line = self.vi.line.take().unwrap();
            self.tabs[self.active].select(ctx, line.origin);
            self.tabs[self.active].edit.scroll = false;
            self.tabs[self.active].restore_scroll = Some(line.scroll);
            self.error.clear();
            self.tabs[self.active].mode = Mode::Normal;
        } else if action == 2 {
            let line = self.vi.line.take().unwrap();
            self.tabs[self.active].mode = Mode::Normal;
            if !line.text.is_empty() {
                self.vi
                    .history
                    .retain(|h| h != &(line.kind, line.text.clone()));
                self.vi.history.push((line.kind, line.text.clone()));
                if line.kind == ':' {
                    if let Err(e) = self.ex(ctx, &line.text) {
                        self.error = e
                    }
                } else {
                    let query = if line.romaji {
                        romaji_pattern(&line.text)
                    } else {
                        line.text
                    };
                    self.vi.query = query.clone();
                    self.vi.back = line.kind == '?';
                    self.tools.search.set_vi_query(query, self.vi.magic);
                    if let Err(e) = self.vi_find(ctx, self.vi.back, line.origin.start) {
                        self.error = e
                    }
                }
            }
        }
    }
    fn incremental(&mut self, ctx: &Context) {
        let Some(line) = &self.vi.line else { return };
        let query = if line.romaji {
            romaji_pattern(&line.text)
        } else {
            line.text.clone()
        };
        let back = line.kind == '?';
        let origin = line.origin.start;
        if query.is_empty() {
            let r = line.origin.clone();
            self.tabs[self.active].select(ctx, r);
            return;
        }
        match self.find_vi_span(&query, back, origin) {
            Ok(r) => {
                self.tabs[self.active].select(ctx, r);
                self.error.clear()
            }
            Err(e) => self.error = e,
        }
    }
    fn find_vi_span(&self, query: &str, back: bool, origin: usize) -> Result<Range<usize>, String> {
        let t = &self.tabs[self.active];
        let re = substitute::compile(query, self.vi.magic, self.tools.search.vi_case())?;
        let text = &t.doc.text;
        let hit = if back {
            re.find_iter(text)
                .filter(|m| m.start() < origin)
                .last()
                .or_else(|| {
                    if self.tools.search.vi_wrap() {
                        re.find_iter(text).last()
                    } else {
                        None
                    }
                })
        } else {
            re.find_iter(text).find(|m| m.start() > origin).or_else(|| {
                if self.tools.search.vi_wrap() {
                    re.find(text)
                } else {
                    None
                }
            })
        };
        hit.map(|m| m.range()).ok_or_else(|| "該当なし".into())
    }
    fn vi_find(&mut self, ctx: &Context, back: bool, origin: usize) -> Result<(), String> {
        let r = self.find_vi_span(&self.vi.query, back, origin)?;
        self.tabs[self.active].select(ctx, r);
        Ok(())
    }
    pub(super) fn vi_repeat(&mut self, ctx: &Context, reverse: bool) {
        if self.vi.query.is_empty() {
            self.error = "直前のvi検索がありません".into();
            return;
        }
        let origin = self.tabs[self.active].edit.selection.start;
        if let Err(e) = self.vi_find(ctx, self.vi.back ^ reverse, origin) {
            self.error = e
        } else {
            self.error.clear()
        }
    }
    pub(super) fn vi_word(&mut self, ctx: &Context) {
        let t = &self.tabs[self.active];
        let text = &t.doc.text;
        let p = t.edit.selection.start;
        let word = |c: char| c.is_alphanumeric() || c == '_';
        if !text[p..].chars().next().is_some_and(word) {
            self.error = "カーソル位置に単語がありません".into();
            return;
        }
        let a = text[..p]
            .char_indices()
            .rev()
            .find(|(_, c)| !word(*c))
            .map_or(0, |(i, c)| i + c.len_utf8());
        let b = text[p..]
            .char_indices()
            .find(|(_, c)| !word(*c))
            .map_or(text.len(), |(i, _)| p + i);
        self.vi.query = format!(r"\<{}\>", regex::escape(&text[a..b]));
        self.vi.back = false;
        self.tools
            .search
            .set_vi_query(self.vi.query.clone(), self.vi.magic);
        self.vi_repeat(ctx, false)
    }
    fn confirm_replace(&mut self, ctx: &Context, key: char) {
        let Some(mut state) = self.vi.confirm.take() else {
            return;
        };
        let c = &state.plan.candidates[state.index];
        let row = c.row;
        if key == 'y' {
            let r = (c.span.start as isize + state.shift) as usize
                ..(c.span.end as isize + state.shift) as usize;
            let t = &mut self.tabs[self.active];
            t.doc.text.replace_range(r, &c.replacement);
            state.shift += c.replacement.len() as isize - c.span.len() as isize;
            state.count += 1;
            state.index += 1;
        } else {
            while state.index < state.plan.candidates.len()
                && state.plan.candidates[state.index].row == row
            {
                state.index += 1
            }
        }
        if let Some(c) = state.plan.candidates.get(state.index) {
            let span = (c.span.start as isize + state.shift) as usize
                ..(c.span.end as isize + state.shift) as usize;
            self.tabs[self.active].select(ctx, span);
            self.vi.confirm = Some(state)
        } else {
            self.vi.confirm = Some(state);
            self.finish_confirmation(ctx)
        }
    }
    fn finish_confirmation(&mut self, ctx: &Context) {
        if let Some(s) = self.vi.confirm.take() {
            let t = &mut self.tabs[self.active];
            t.edit.undo.truncate(s.undo);
            t.remember(s.old);
            let p = t.edit.selection.start.min(t.doc.text.len());
            let p = bounds(&t.doc.text, p).0;
            t.select(ctx, p..p);
            self.error = format!("{} 件置換", s.count);
        }
    }
    pub(super) fn vi_bar(&mut self, ctx: &Context) {
        if !self.vi.active() {
            return;
        }
        TopBottomPanel::bottom("vi-command")
            .exact_height(crate::appearance::row_height(ctx).max(36.))
            .show(ctx, |ui| {
                if self.vi.confirm.is_some() {
                    ui.label("置換しますか？  y 承認  n 次の行へ  Esc 中断");
                    return;
                }
                let line = self.vi.line.as_ref().unwrap();
                let prefix = if line.romaji {
                    "g/".into()
                } else {
                    line.kind.to_string()
                };
                let font = FontId::proportional(crate::appearance::ui_size(ctx));
                let content = format!("{prefix}{}", line.text);
                let galley = ui.fonts(|f| f.layout_no_wrap(content, font.clone(), Color32::BLACK));
                let before = format!("{prefix}{}", &line.text[..line.cursor]);
                let x = ui.fonts(|f| f.layout_no_wrap(before, font, Color32::BLACK).size().x);
                let offset = (x - ui.available_width() + 18.).max(0.);
                let p = ui.min_rect().min - vec2(offset, 0.);
                ui.painter().galley(p, galley, Color32::BLACK);
                ui.painter().vline(
                    p.x + x,
                    ui.min_rect().top()..=ui.min_rect().top() + 24.,
                    Stroke::new(1_f32, Color32::BLACK),
                );
            });
    }
}
