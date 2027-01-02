use super::Tab;
use eframe::egui::{
    Context, Id, TextEdit,
    text::{CCursor, CCursorRange},
};
use std::ops::Range;
use unicode_width::UnicodeWidthChar;

pub type Snapshot = (String, Range<usize>, std::collections::HashMap<char, usize>);
#[derive(Default)]
pub struct Editing {
    pub readonly: bool,
    pub table: bool,
    pub rect: bool,
    pub selection: Range<usize>,
    pub scroll: bool,
    pub undo: Vec<Snapshot>,
    pub redo: Vec<Snapshot>,
}
pub fn byte(s: &str, n: usize) -> usize {
    s.char_indices().nth(n).map_or(s.len(), |x| x.0)
}
pub fn width_with_tab(s: &str, tab_width: usize) -> usize {
    s.chars()
        .fold(0, |x, c| x + advance(c, x, tab_width.max(1)))
}
fn advance(c: char, x: usize, tab_width: usize) -> usize {
    if c == '\t' {
        tab_width - x % tab_width
    } else {
        c.width().unwrap_or(0)
    }
}
fn edge_with_tab(s: &str, col: usize, right: bool, tab_width: usize) -> usize {
    let mut x = 0;
    for (i, c) in s.char_indices() {
        let next = x + advance(c, x, tab_width.max(1));
        if next > col {
            return if right && x < col {
                i + c.len_utf8()
            } else {
                i
            };
        }
        x = next;
    }
    s.len()
}
pub fn table_text(s: &str, tab_width: usize) -> String {
    let mut sizes = Vec::new();
    for line in s.lines() {
        for (i, part) in line.split('\t').enumerate() {
            if sizes.len() <= i {
                sizes.push(0)
            }
            sizes[i] = sizes[i].max(width_with_tab(part, tab_width));
        }
    }
    s.split('\n')
        .map(|line| {
            let mut out = String::new();
            for (i, c) in line.split('\t').enumerate() {
                if i > 0 {
                    out.push_str(" │ ")
                }
                out.push_str(c);
                out.push_str(
                    &" ".repeat(
                        sizes
                            .get(i)
                            .copied()
                            .unwrap_or(0)
                            .saturating_sub(width_with_tab(c, tab_width)),
                    ),
                );
            }
            out
        })
        .collect::<Vec<_>>()
        .join("\n")
}
impl Tab {
    #[cfg(test)]
    pub fn lines_command(&mut self, ctx: &Context, id: usize) {
        self.lines_command_with(ctx, id, 80, 4, 4);
    }

    pub fn locked(&self) -> bool {
        self.edit.readonly || self.edit.table
    }
    pub fn snapshot(&self) -> Snapshot {
        (
            self.doc.text.clone(),
            self.edit.selection.clone(),
            self.marks.clone(),
        )
    }
    pub fn remember(&mut self, old: Snapshot) {
        if old.0 == self.doc.text {
            return;
        }
        self.marks = old.2.clone();
        let current_text = self.doc.text.clone();
        self.adjust_marks(&old.0, &current_text);
        self.edit.redo.clear();
        if self.edit.undo.len() >= 64 {
            self.edit.undo.remove(0);
        }
        self.edit.undo.push(old);
    }
    pub fn select(&mut self, ctx: &Context, range: Range<usize>) {
        let id = Id::new(("doc", self.id));
        let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
        let cursor = |i| CCursor::new(self.doc.text[..i].chars().count());
        state.cursor.set_char_range(Some(CCursorRange::two(
            cursor(range.start),
            cursor(range.end),
        )));
        state.store(ctx, id);
        self.selected = !range.is_empty();
        self.edit.selection = range;
        self.edit.scroll = true;
        ctx.request_repaint();
    }
    pub fn change(&mut self, ctx: &Context, text: String, range: Range<usize>) {
        if self.locked() {
            return;
        }
        let old = self.snapshot();
        self.doc.text = text;
        self.remember(old);
        self.select(ctx, range);
    }
    pub fn history(&mut self, ctx: &Context, redo: bool) {
        if self.locked() {
            return;
        }
        let now = self.snapshot();
        let target = if redo {
            self.edit.redo.pop()
        } else {
            self.edit.undo.pop()
        };
        if let Some((s, r, marks)) = target {
            self.adjust_marks(&now.0, &s);
            self.marks = marks;
            if redo {
                self.edit.undo.push(now)
            } else {
                self.edit.redo.push(now)
            }
            self.doc.text = s;
            self.select(ctx, r)
        }
    }
    pub fn line_range(&self) -> Range<usize> {
        let r = &self.edit.selection;
        let s = &self.doc.text;
        let start = s[..r.start].bytes().filter(|&b| b == 10).count();
        let end = start
            + 1
            + s[r.clone()]
                .strip_suffix('\n')
                .unwrap_or(&s[r.clone()])
                .bytes()
                .filter(|&b| b == 10)
                .count();
        start..end
    }
    pub fn lines_command_with(
        &mut self,
        ctx: &Context,
        id: usize,
        alignment_width: usize,
        indent_width: usize,
        tab_width: usize,
    ) {
        let mut r = self.line_range();
        let mut lines = self
            .doc
            .text
            .split('\n')
            .map(str::to_owned)
            .collect::<Vec<_>>();
        match id {
            28 if r.start > 0 => {
                lines[r.start - 1..r.end].rotate_left(1);
                r.start -= 1;
                r.end -= 1;
            }
            29 if r.end < lines.len() => {
                lines[r.start..=r.end].rotate_right(1);
                r.start += 1;
                r.end += 1;
            }
            28 | 29 => return,
            _ => {
                for line in &mut lines[r.clone()] {
                    let raw = line.trim_matches([' ', '\t']);
                    let pad = alignment_width.saturating_sub(width_with_tab(raw, tab_width));
                    *line = match id {
                        30 => line
                            .strip_prefix('\t')
                            .unwrap_or_else(|| {
                                &line[line
                                    .bytes()
                                    .take(indent_width)
                                    .take_while(|&b| b == 32)
                                    .count()..]
                            })
                            .into(),
                        31 => format!("{}{line}", " ".repeat(indent_width)),
                        _ if raw.is_empty() => String::new(),
                        _ => format!(
                            "{}{raw}",
                            " ".repeat(match id {
                                11 => pad / 2,
                                12 => pad,
                                _ => 0,
                            })
                        ),
                    }
                }
            }
        }
        let start = lines[..r.start].iter().map(|x| x.len() + 1).sum::<usize>();
        let end = start + lines[r].join("\n").len();
        self.change(ctx, lines.join("\n"), start..end);
    }
    pub fn blocks(&self) -> Vec<Range<usize>> {
        let s = &self.doc.text;
        let r = &self.edit.selection;
        let tab_width = self.effective_tab_width();
        let col = |i: usize| width_with_tab(s[..i].rsplit('\n').next().unwrap(), tab_width);
        let (a, b) = (col(r.start), col(r.end));
        let mut offset = s[..r.start].rfind('\n').map_or(0, |p| p + 1);
        let mut blocks = vec![];
        for line in s[offset..].split('\n') {
            if offset > r.end {
                break;
            }
            let start = edge_with_tab(line, a.min(b), false, tab_width);
            let end = edge_with_tab(line, a.max(b), true, tab_width);
            blocks.push(offset + start..offset + end);
            offset += line.len() + 1;
        }
        blocks
    }
    pub fn paste_columns(&mut self, ctx: &Context, paste: &str) {
        let mut lines = self
            .doc
            .text
            .split('\n')
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let (row, col) = self.position;
        for (i, part) in paste.lines().enumerate() {
            if row + i >= lines.len() {
                lines.resize(row + i + 1, String::new())
            }
            let s = &mut lines[row + i];
            let tab_width = self.effective_tab_width();
            s.push_str(&" ".repeat(col.saturating_sub(width_with_tab(s, tab_width))));
            s.insert_str(edge_with_tab(s, col, false, tab_width), part);
        }
        let at = self.edit.selection.start;
        self.change(ctx, lines.join("\n"), at..at)
    }
}
