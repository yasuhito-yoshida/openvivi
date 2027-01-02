use super::{Editor, Tab, edit::Snapshot, tabs::NormalChange};
use eframe::egui::*;
#[derive(Default, PartialEq, Debug)]
pub(super) enum Mode {
    #[default]
    Normal,
    Insert,
}

/// Track one TextEdit's composition, independently of the OS notification order.
#[derive(Default)]
pub(super) struct Composition {
    active: bool,
    preedit: bool,
}

impl Composition {
    /// Returns whether this batch belongs to IME input.
    pub(super) fn filter(&mut self, events: &mut Vec<Event>) -> bool {
        let mut composing = self.active;
        let mut cancel = None;
        for (index, event) in events.iter().enumerate() {
            match event {
                Event::Ime(ImeEvent::Enabled) => self.active = true,
                Event::Ime(ImeEvent::Preedit(text)) => {
                    self.active = true;
                    self.preedit = !text.is_empty();
                }
                Event::Ime(ImeEvent::Commit(_)) => {
                    // Windows may send Disabled immediately before Commit.
                    cancel = None;
                    *self = Self::default();
                }
                Event::Ime(ImeEvent::Disabled) => {
                    if !self.active {
                        continue;
                    }
                    if self.preedit {
                        cancel = Some(index);
                    }
                    *self = Self::default();
                }
                // A new selection must never be deleted by a late Disabled.
                Event::PointerButton { pressed: true, .. } | Event::WindowFocused(false) => {
                    *self = Self::default();
                    continue;
                }
                _ => continue,
            }
            composing = true;
        }
        if let Some(index) = cancel {
            // egui clears the selected preedit on empty Preedit, not Disabled.
            events.insert(index, Event::Ime(ImeEvent::Preedit(String::new())));
        }
        if composing {
            events.retain(|e| {
                !matches!(
                    e,
                    Event::Key {
                        key: Key::Enter,
                        pressed: true,
                        ..
                    }
                )
            });
        }
        composing
    }
}

pub fn prev(s: &str, p: usize) -> usize {
    s[..p].char_indices().next_back().map_or(0, |x| x.0)
}
pub fn next(s: &str, p: usize) -> usize {
    s[p..].chars().next().map_or(p, |c| p + c.len_utf8())
}
pub fn bounds(s: &str, p: usize) -> (usize, usize) {
    (
        s[..p].rfind('\n').map_or(0, |n| n + 1),
        s[p..].find('\n').map_or(s.len(), |n| p + n),
    )
}
impl Tab {
    pub fn normal_cursor(&mut self, ctx: &Context) {
        let p = self.edit.selection.start.min(self.doc.text.len());
        let (a, b) = bounds(&self.doc.text, p);
        let p = if p == b && p > a {
            prev(&self.doc.text, p)
        } else {
            p
        };
        self.select(ctx, p..p);
    }
    fn flush_insert(&mut self, ctx: &Context, events: &mut Vec<Event>) {
        for event in std::mem::take(events) {
            let range = self.edit.selection.clone();
            let mut text = self.doc.text.clone();
            let inserted = match event {
                Event::Text(s) | Event::Paste(s) | Event::Ime(ImeEvent::Commit(s)) => Some(s),
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    ..
                } => Some("\n".into()),
                Event::Key {
                    key: Key::Tab,
                    pressed: true,
                    ..
                } => Some("\t".into()),
                Event::Key {
                    key: Key::Backspace,
                    pressed: true,
                    ..
                } => {
                    let start = if range.is_empty() {
                        prev(&text, range.start)
                    } else {
                        range.start
                    };
                    text.replace_range(start..range.end, "");
                    self.change(ctx, text, start..start);
                    None
                }
                Event::Key {
                    key: Key::Delete,
                    pressed: true,
                    ..
                } => {
                    let end = if range.is_empty() {
                        next(&text, range.end)
                    } else {
                        range.end
                    };
                    text.replace_range(range.start..end, "");
                    self.change(ctx, text, range.start..range.start);
                    None
                }
                _ => None,
            };
            if let Some(s) = inserted {
                let at = range.start + s.len();
                text = self.doc.text.clone();
                text.replace_range(range, &s);
                self.change(ctx, text, at..at);
            }
        }
    }
    pub fn finish_insert(&mut self, ctx: &Context) {
        let operator_change_insert = std::mem::take(&mut self.operator_change_insert);
        if let Some((old, len)) = self.insertion.take() {
            if operator_change_insert
                && let Some(NormalChange::Operator { inserted, .. }) = self.last_change.as_mut()
            {
                *inserted = inserted_between(&old.0, &self.doc.text);
            }
            self.edit.undo.truncate(len);
            self.remember(old)
        }
        let p = self.edit.selection.end;
        let (a, _) = bounds(&self.doc.text, p);
        let p = if p > a { prev(&self.doc.text, p) } else { p };
        self.mode = Mode::Normal;
        self.select(ctx, p..p);
    }
    pub fn begin_insert(&mut self, ctx: &Context, key: char) {
        if self.locked() {
            return;
        }
        self.normal_cursor(ctx);
        let p = self.edit.selection.start;
        let (a, b) = bounds(&self.doc.text, p);
        self.insertion = Some((self.snapshot(), self.edit.undo.len()));
        self.operator_change_insert = false;
        let at = match key {
            'a' => next(&self.doc.text, p).min(b),
            'I' => {
                a + self.doc.text[a..b]
                    .bytes()
                    .take_while(|b| matches!(b, b' ' | b'\t'))
                    .count()
            }
            'A' => b,
            'o' => {
                self.doc.text.insert(b, '\n');
                b + 1
            }
            'O' => {
                self.doc.text.insert(a, '\n');
                a
            }
            _ => p,
        };
        self.mode = Mode::Insert;
        self.select(ctx, at..at);
    }
    pub fn move_normal(&mut self, ctx: &Context, key: char) {
        let p = self.edit.selection.start;
        let (a, b) = bounds(&self.doc.text, p);
        let at = match key {
            'h' => prev(&self.doc.text, p).max(a),
            'l' => next(&self.doc.text, p).min(if b > a { prev(&self.doc.text, b) } else { b }),
            '0' => a,
            '$' => {
                if b > a {
                    prev(&self.doc.text, b)
                } else {
                    b
                }
            }
            'j' | 'k' => {
                let col =
                    super::edit::width_with_tab(&self.doc.text[a..p], self.effective_tab_width());
                let row = if key == 'j' {
                    if b == self.doc.text.len() {
                        return;
                    } else {
                        b + 1
                    }
                } else {
                    if a == 0 {
                        return;
                    } else {
                        bounds(&self.doc.text, a - 1).0
                    }
                };
                let end = bounds(&self.doc.text, row).1;
                let mut x = 0;
                let mut at = row;
                for (i, c) in self.doc.text[row..end].char_indices() {
                    let w = if c == '\t' {
                        self.effective_tab_width() - x % self.effective_tab_width()
                    } else {
                        unicode_width::UnicodeWidthChar::width(c).unwrap_or(0)
                    };
                    if x + w > col {
                        break;
                    }
                    x += w;
                    at = row + i + c.len_utf8();
                }
                if at == end && end > row {
                    prev(&self.doc.text, end)
                } else {
                    at
                }
            }
            _ => return,
        };
        self.select(ctx, at..at);
    }
}

fn inserted_between(before: &str, after: &str) -> String {
    let prefix = before
        .char_indices()
        .zip(after.char_indices())
        .take_while(|((_, a), (_, b))| a == b)
        .last()
        .map_or(0, |((i, c), _)| i + c.len_utf8());
    let mut before_end = before.len();
    let mut after_end = after.len();
    while before_end > prefix && after_end > prefix {
        let a = before[..before_end].chars().next_back().unwrap();
        let b = after[..after_end].chars().next_back().unwrap();
        if a != b {
            break;
        }
        before_end -= a.len_utf8();
        after_end -= b.len_utf8();
    }
    after[prefix.min(after_end)..after_end].to_owned()
}
impl Editor {
    pub(super) fn vi_events(&mut self, ctx: &Context) {
        if self.vi.active() {
            self.vi_line_events(ctx);
            return;
        }
        let mut events = ctx.input_mut(|i| std::mem::take(&mut i.events));
        let tab = &mut self.tabs[self.active];
        if tab.mode == Mode::Insert && !tab.locked() {
            tab.ime.filter(&mut events);
        } else {
            tab.ime = Default::default();
        }
        let mut output = vec![];
        let mut suppress_colon = false;
        for event in events {
            if self.vi.mark_wait.is_some()
                && matches!(
                    event,
                    Event::WindowFocused(false) | Event::PointerButton { pressed: true, .. }
                )
            {
                self.cancel_mark_wait();
            }
            if self.vi.yank_wait.is_some()
                && matches!(
                    event,
                    Event::WindowFocused(false) | Event::PointerButton { pressed: true, .. }
                )
            {
                self.cancel_yank_wait();
            }
            if self.vi.normal_count.is_some()
                && matches!(
                    event,
                    Event::WindowFocused(false) | Event::PointerButton { pressed: true, .. }
                )
            {
                self.cancel_normal_count();
            }
            if self.vi.operator_wait.is_some()
                && matches!(
                    event,
                    Event::WindowFocused(false) | Event::PointerButton { pressed: true, .. }
                )
            {
                self.cancel_operator_wait();
            }
            let cancelled_wait = match &event {
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                }
                | Event::Key {
                    key: Key::C,
                    pressed: true,
                    modifiers: Modifiers { ctrl: true, .. },
                    ..
                } => {
                    let mark = self.cancel_mark_wait();
                    let yank = self.cancel_yank_wait();
                    let count = self.cancel_normal_count();
                    let operator = self.cancel_operator_wait();
                    mark || yank || count || operator
                }
                _ => false,
            };
            if suppress_colon && matches!(&event,Event::Text(s) if s==":") {
                suppress_colon = false;
                continue;
            }
            if self.vi.active() {
                if matches!(&event,Event::Text(s) if s==":"&&ctx.input(|i|i.modifiers.ctrl)) {
                    continue;
                }
                self.vi_event(ctx, event);
                continue;
            }
            let t = &mut self.tabs[self.active];
            match event {
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                } => {
                    if cancelled_wait {
                        // The pending command owns Escape; do not let it reach the document.
                    } else if t.mode == Mode::Insert {
                        t.flush_insert(ctx, &mut output);
                        t.finish_insert(ctx)
                    } else {
                        t.normal_cursor(ctx)
                    }
                }
                Event::Text(text) if t.mode == Mode::Normal => {
                    for c in text.chars() {
                        if self.tabs[self.active].mode == Mode::Insert && !self.vi.active() {
                            output.push(Event::Text(c.to_string()));
                            continue;
                        }
                        if self.vi.active() {
                            self.vi_event(ctx, Event::Text(c.to_string()));
                            continue;
                        }
                        if self.mark_text(ctx, c) {
                            continue;
                        }
                        if self.vi.yank_wait.is_some() {
                            self.normal_yank_key(c);
                            continue;
                        }
                        if self.normal_count_digit(c) {
                            continue;
                        }
                        if self.vi.normal_count.as_deref() == Some("!") {
                            self.vi.normal_count = None;
                            self.error = "コマンド件数の数値が大きすぎます".into();
                            self.cancel_operator_wait();
                            if c == 'y' {
                                self.vi.yank_wait = Some(super::vi::YankWait::InvalidY);
                            }
                            continue;
                        }
                        let count = match self.take_normal_count() {
                            Ok(count) => count,
                            Err(()) => continue,
                        };
                        if self.vi.operator_wait.is_some() {
                            self.normal_operator_key(ctx, c, count);
                            continue;
                        }
                        if c == 'y' {
                            if let Some(count) = count {
                                self.vi.yank_wait = Some(super::vi::YankWait::Confirm(count));
                                self.error = format!("{count} 行をヤンク。yで確定");
                            } else {
                                self.normal_yank_key(c);
                            }
                            continue;
                        }
                        if matches!(c, 'p' | 'P') {
                            self.normal_put(ctx, c == 'P', count.unwrap_or(1));
                            continue;
                        }
                        if c == '.' {
                            self.normal_repeat(ctx, count);
                            continue;
                        }
                        if c == 'x' {
                            self.normal_delete(ctx, count.unwrap_or(1));
                            continue;
                        }
                        if c == 'd' || c == 'c' {
                            let kind = if c == 'd' {
                                super::vi::OperatorKind::Delete
                            } else {
                                super::vi::OperatorKind::Change
                            };
                            self.normal_operator_start(kind, count.unwrap_or(1));
                            continue;
                        }
                        if count.is_some() {
                            self.error = "件数を付けられないコマンドです".into();
                            continue;
                        }
                        let t = &mut self.tabs[self.active];
                        match c {
                            'i' | 'a' | 'I' | 'A' | 'o' | 'O' => t.begin_insert(ctx, c),
                            'h' | 'j' | 'k' | 'l' | '0' | '$' => t.move_normal(ctx, c),
                            'u' => t.history(ctx, false),
                            ':' | '/' | '?' => self.begin_vi_line(ctx, c, false),
                            'n' | 'N' => self.vi_repeat(ctx, c == 'N'),
                            '*' => self.vi_word(ctx),
                            'g' => self.vi.pending_g = true,
                            _ => {}
                        }
                        if c == '/' && self.vi.pending_g {
                            self.vi.pending_g = false;
                            if let Some(l) = &mut self.vi.line {
                                l.romaji = true
                            }
                        }
                    }
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if t.mode == Mode::Normal => {
                    if modifiers.ctrl && key == Key::C && cancelled_wait {
                        // Ctrl+C cancels only the pending mark operation.
                    } else if modifiers.ctrl && key == Key::R {
                        t.history(ctx, true)
                    } else if modifiers.is_none() {
                        let c = match key {
                            Key::ArrowLeft => 'h',
                            Key::ArrowRight => 'l',
                            Key::ArrowUp => 'k',
                            Key::ArrowDown => 'j',
                            Key::Home => '0',
                            Key::End => '$',
                            _ => continue,
                        };
                        t.move_normal(ctx, c)
                    }
                }
                Event::Key {
                    key: Key::Semicolon,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.ctrl => {
                    self.begin_vi_line(ctx, ':', false);
                    suppress_colon = true
                }
                Event::Text(text) if text == ":" && ctx.input(|i| i.modifiers.ctrl) => {}
                Event::Paste(text) if t.mode == Mode::Insert => {
                    output.push(Event::Paste(text.replace("\r\n", "\n")))
                }
                e if t.mode == Mode::Insert => output.push(e),
                _ => {}
            }
        }
        ctx.input_mut(|i| i.events = output);
    }
}
pub type InsertSession = (Snapshot, usize);
