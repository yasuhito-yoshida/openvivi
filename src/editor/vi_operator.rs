use super::ex_address::{operator_range, word_spans};
use super::tabs::NormalChange;
use super::*;

impl Editor {
    pub(super) fn normal_delete(&mut self, ctx: &Context, count: usize) -> bool {
        if self.tabs[self.active].locked() {
            self.error = "本文は変更できません".into();
            return true;
        }
        let tab = &self.tabs[self.active];
        let cursor = tab.edit.selection.start;
        let (_, line_end) = super::input::bounds(&tab.doc.text, cursor);
        if cursor >= line_end {
            self.error = "削除する文字がありません".into();
            return true;
        }
        let end = tab.doc.text[cursor..line_end]
            .char_indices()
            .nth(count)
            .map_or(line_end, |(offset, _)| cursor + offset);
        let deleted = tab.doc.text[cursor..end].to_owned();
        let mut updated = tab.doc.text.clone();
        updated.replace_range(cursor..end, "");
        let tab = &mut self.tabs[self.active];
        tab.change(ctx, updated, cursor..cursor);
        tab.normal_cursor(ctx);
        self.ex_register = Some(Register {
            text: deleted,
            kind: RegisterKind::Character,
        });
        tab.last_change = Some(NormalChange::Delete { count });
        self.error.clear();
        true
    }

    pub(super) fn normal_operator_start(&mut self, kind: super::vi::OperatorKind, count: usize) {
        if self.tabs[self.active].locked() {
            self.error = "本文は変更できません".into();
            return;
        }
        self.vi.operator_wait = Some(super::vi::OperatorWait { kind, count });
        self.error = "演算子のモーションを入力してください".into();
    }

    pub(super) fn normal_operator_key(
        &mut self,
        ctx: &Context,
        motion: char,
        motion_count: Option<usize>,
    ) {
        let Some(operator) = self.vi.operator_wait.take() else {
            return;
        };
        let line_operator = matches!(
            (operator.kind, motion),
            (super::vi::OperatorKind::Delete, 'd') | (super::vi::OperatorKind::Change, 'c')
        );
        if !line_operator && !matches!(motion, 'w' | 'e' | 'b' | 'h' | 'l' | '0' | '$') {
            self.error = "未対応または不正な演算子モーションです".into();
            return;
        }
        let count = match operator
            .count
            .checked_mul(motion_count.unwrap_or(1))
            .filter(|count| *count > 0)
        {
            Some(count) => count,
            None => {
                self.error = "演算子件数が大きすぎます".into();
                return;
            }
        };
        self.normal_operator_apply(ctx, operator.kind, motion, count, None);
    }

    pub(super) fn normal_operator_apply(
        &mut self,
        ctx: &Context,
        kind: super::vi::OperatorKind,
        motion: char,
        count: usize,
        replacement: Option<&str>,
    ) -> bool {
        if self.tabs[self.active].locked() {
            self.error = "本文は変更できません".into();
            return true;
        }
        let tab = &self.tabs[self.active];
        let text = &tab.doc.text;
        let cursor = tab.edit.selection.start;
        let line_operator = matches!(
            (kind, motion),
            (super::vi::OperatorKind::Delete, 'd') | (super::vi::OperatorKind::Change, 'c')
        );
        let (range, register_range, register_kind, insert_at) = if line_operator {
            let start = super::input::bounds(text, cursor).0;
            let mut end = start;
            for _ in 0..count {
                if end >= text.len() {
                    break;
                }
                end = text[end..]
                    .find('\n')
                    .map_or(text.len(), |offset| end + offset + 1);
            }
            if end == start {
                self.error = "対象行がありません".into();
                return true;
            }
            let full = start..end;
            if kind == super::vi::OperatorKind::Change {
                let line_end = super::input::bounds(text, cursor).1;
                let indent = text[start..line_end]
                    .bytes()
                    .take_while(|byte| matches!(byte, b' ' | b'\t'))
                    .count();
                let delete_end = if full.end > start && text.as_bytes()[full.end - 1] == b'\n' {
                    full.end - 1
                } else {
                    full.end
                };
                (
                    start + indent..delete_end,
                    full,
                    RegisterKind::Line,
                    Some(start + indent),
                )
            } else {
                (full.clone(), full, RegisterKind::Line, None)
            }
        } else {
            let change_word = kind == super::vi::OperatorKind::Change
                && motion == 'w'
                && word_spans(
                    text,
                    super::input::bounds(text, cursor).0,
                    super::input::bounds(text, cursor).1,
                )
                .iter()
                .any(|span| span.start <= cursor && cursor < span.end);
            let effective_motion = if change_word { 'e' } else { motion };
            let range = match operator_range(text, cursor, effective_motion, count) {
                Some(range) if !range.is_empty() => range,
                _ => {
                    self.error = "演算子の対象文字がありません".into();
                    return true;
                }
            };
            (range.clone(), range, RegisterKind::Character, None)
        };
        let mut register_text = text[register_range].to_owned();
        if register_kind == RegisterKind::Line && !register_text.ends_with('\n') {
            register_text.push('\n');
        }
        let old = tab.snapshot();
        let undo_len = tab.edit.undo.len();
        let mut updated = text.clone();
        let replacement_text = replacement.unwrap_or("");
        updated.replace_range(range.clone(), replacement_text);
        let target = insert_at.unwrap_or(range.start + replacement_text.len());
        let tab = &mut self.tabs[self.active];
        tab.change(ctx, updated, target..target);
        self.ex_register = Some(Register {
            text: register_text,
            kind: register_kind,
        });
        tab.last_change = Some(NormalChange::Operator {
            kind,
            motion,
            count,
            inserted: String::new(),
        });
        self.error.clear();
        if kind == super::vi::OperatorKind::Change && replacement.is_none() {
            tab.insertion = Some((old, undo_len));
            tab.operator_change_insert = true;
            tab.mode = Mode::Insert;
            tab.select(ctx, target..target);
        } else {
            tab.operator_change_insert = false;
            tab.normal_cursor(ctx);
        }
        true
    }

    pub(super) fn cancel_operator_wait(&mut self) -> bool {
        if self.vi.operator_wait.take().is_some() {
            self.error.clear();
            true
        } else {
            false
        }
    }
}
