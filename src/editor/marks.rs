use super::{Editor, Tab, input::bounds};
use eframe::egui::Context;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub(crate) struct FileMark {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
}

fn line_column(text: &str, byte: usize) -> (usize, usize) {
    let byte = byte.min(text.len());
    let line = text[..byte].bytes().filter(|b| *b == b'\n').count();
    let start = text[..byte].rfind('\n').map_or(0, |n| n + 1);
    (line, text[start..byte].chars().count())
}

fn byte_at(text: &str, line: usize, column: usize) -> usize {
    let start = text
        .match_indices('\n')
        .nth(line.saturating_sub(1))
        .map_or(0, |(i, _)| i + 1);
    let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
    start
        + text[start..end]
            .char_indices()
            .nth(column)
            .map_or_else(|| text[start..end].len(), |(i, _)| i)
}

impl Editor {
    pub(super) fn mark_text(&mut self, ctx: &Context, value: char) -> bool {
        if let Some(wait) = self.vi.mark_wait.take() {
            if !value.is_ascii_alphabetic() {
                self.error = "マーク名は英字1文字です".into();
                return true;
            }
            self.error.clear();
            match wait {
                super::vi::MarkWait::Set => self.set_mark(value),
                super::vi::MarkWait::Line | super::vi::MarkWait::Exact => {
                    self.goto_mark(ctx, value, wait == super::vi::MarkWait::Exact)
                }
            }
            return true;
        }
        if self.tabs[self.active].mode != super::Mode::Normal {
            return false;
        }
        let wait = match value {
            'm' => super::vi::MarkWait::Set,
            '\'' => super::vi::MarkWait::Line,
            '`' => super::vi::MarkWait::Exact,
            _ => return false,
        };
        self.vi.mark_wait = Some(wait);
        self.error = match wait {
            super::vi::MarkWait::Set => "マーク名を入力 (a-z / A-Z)".into(),
            super::vi::MarkWait::Line => "移動先のマーク名を入力 (a-z / A-Z)".into(),
            super::vi::MarkWait::Exact => "移動先のマーク名を入力 (a-z / A-Z)".into(),
        };
        true
    }

    fn set_mark(&mut self, name: char) {
        let tab = &self.tabs[self.active];
        let byte = tab.edit.selection.start.min(tab.doc.text.len());
        let (line, column) = line_column(&tab.doc.text, byte);
        if name.is_ascii_lowercase() {
            self.tabs[self.active].marks.insert(name, byte);
        } else if let Some(path) = tab.doc.path() {
            let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
            self.tabs[self.active].marks.insert(name, byte);
            self.file_marks
                .insert(name, FileMark { path, line, column });
        } else {
            self.error = "ファイルマークには保存済み文書が必要です".into();
        }
    }

    fn goto_mark(&mut self, ctx: &Context, name: char, exact: bool) {
        let (target, byte) = if name.is_ascii_lowercase() {
            let Some(byte) = self.tabs[self.active].marks.get(&name).copied() else {
                self.error = format!("マーク '{name}' は登録されていません");
                return;
            };
            (self.active, byte.min(self.tabs[self.active].doc.text.len()))
        } else {
            let Some(mark) = self.file_marks.get(&name).cloned() else {
                self.error = format!("マーク '{name}' は登録されていません");
                return;
            };
            let target = if let Some(index) = self.find_path(&mark.path) {
                index
            } else {
                self.open(mark.path.clone());
                let Some(index) = self.find_path(&mark.path) else {
                    return;
                };
                index
            };
            let byte = self.tabs[target]
                .marks
                .get(&name)
                .copied()
                .unwrap_or_else(|| byte_at(&self.tabs[target].doc.text, mark.line, mark.column));
            (target, byte)
        };
        if name.is_ascii_uppercase() {
            self.tabs[target].marks.insert(name, byte);
        }
        self.switch(target);
        let text = &self.tabs[target].doc.text;
        let byte = if exact {
            byte
        } else {
            let (start, end) = bounds(text, byte);
            text[start..end]
                .char_indices()
                .find(|(_, ch)| !ch.is_whitespace())
                .map_or(start, |(i, _)| start + i)
        };
        self.tabs[target].mode = super::Mode::Normal;
        self.tabs[target].select(ctx, byte..byte);
    }

    pub(super) fn cancel_mark_wait(&mut self) -> bool {
        if self.vi.mark_wait.take().is_some() {
            self.error.clear();
            true
        } else {
            false
        }
    }

    pub(super) fn sync_file_marks(&mut self, tab_index: usize) {
        let tab = &self.tabs[tab_index];
        let Some(path) = tab.doc.path() else { return };
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let names = self
            .file_marks
            .iter()
            .filter(|(_, mark)| mark.path == path)
            .map(|(name, _)| *name)
            .collect::<Vec<_>>();
        for name in names {
            if let Some(byte) = tab.marks.get(&name) {
                if let Some(mark) = self.file_marks.get_mut(&name) {
                    (mark.line, mark.column) = line_column(&tab.doc.text, *byte);
                }
            } else {
                self.file_marks.remove(&name);
            }
        }
    }

    pub(super) fn update_file_mark_path(
        &mut self,
        old: Option<&std::path::Path>,
        new: &std::path::Path,
    ) {
        let Some(old) = old else { return };
        let old = old.canonicalize().unwrap_or_else(|_| old.to_path_buf());
        let new = new.canonicalize().unwrap_or_else(|_| new.to_path_buf());
        for mark in self.file_marks.values_mut().filter(|mark| mark.path == old) {
            mark.path = new.clone();
        }
    }
}

impl Tab {
    pub(super) fn adjust_marks(&mut self, old: &str, new: &str) {
        if old == new || self.marks.is_empty() {
            return;
        }
        let prefix = old
            .char_indices()
            .zip(new.char_indices())
            .take_while(|((_, a), (_, b))| a == b)
            .last()
            .map_or(0, |((i, c), _)| i + c.len_utf8());
        let suffix = old[prefix..]
            .chars()
            .rev()
            .zip(new[prefix..].chars().rev())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum::<usize>();
        let old_end = old.len().saturating_sub(suffix).max(prefix);
        let new_end = new.len().saturating_sub(suffix).max(prefix);
        let removed_whole_lines = old_end > prefix
            && (old[prefix..old_end].contains('\n')
                || (prefix == 0 && old_end == old.len() && new.is_empty()));
        if removed_whole_lines {
            self.marks
                .retain(|_, position| *position < prefix || *position > old_end);
        }
        for position in self.marks.values_mut() {
            if *position > old_end {
                *position = position.saturating_add_signed(new_end as isize - old_end as isize);
            } else if *position >= prefix {
                *position = new_end.min(new.len());
            }
        }
    }
}
