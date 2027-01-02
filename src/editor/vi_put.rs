use super::ex_address::{line_count, line_start};
use super::tabs::NormalChange;
use super::*;
use std::sync::LazyLock;

static PUT_TRACE_ENABLED: LazyLock<bool> =
    LazyLock::new(|| std::env::var("OPENVIVI_PUT_TRACE").as_deref() == Ok("enabled"));

pub(super) fn trace_put(message: std::fmt::Arguments<'_>) {
    if *PUT_TRACE_ENABLED {
        eprintln!("[PUT] {message}");
    }
}

impl Editor {
    pub(super) fn put_lines(
        &mut self,
        ctx: &Context,
        line: usize,
        before: bool,
        register: &Register,
        repetitions: usize,
    ) -> Result<(), String> {
        if self.tabs[self.active].locked() {
            trace_put(format_args!(
                "result=locked line={} before={before}",
                line + 1
            ));
            return Err("本文は変更できません".into());
        }
        if register.text.is_empty() {
            trace_put(format_args!(
                "result=empty-register line={} before={before}",
                line + 1
            ));
            return Err("ヤンクされた行がありません".into());
        }
        let text = &self.tabs[self.active].doc.text;
        let count = line_count(text);
        let at_eof = line == count && self.tabs[self.active].edit.selection.start == text.len();
        trace_put(format_args!(
            "request line={} before={before} at_eof={at_eof} cursor_byte={} text_bytes={} lines={} register_bytes={} register_lines={}",
            line + 1,
            self.tabs[self.active].edit.selection.start,
            text.len(),
            count,
            register.text.len(),
            register.text.lines().count()
        ));
        if line >= count && !at_eof {
            trace_put(format_args!(
                "result=out-of-range line={} lines={count}",
                line + 1
            ));
            return Err("行番号が範囲外です".into());
        }
        let insert_at = if at_eof {
            text.len()
        } else if before {
            line_start(text, line)
        } else if line + 1 < count {
            line_start(text, line + 1)
        } else {
            text.len()
        };
        let needs_separator = insert_at == text.len() && !text.is_empty() && !text.ends_with('\n');
        trace_put(format_args!(
            "insert insert_byte={insert_at} needs_separator={needs_separator}"
        ));
        let mut updated = text.clone();
        let insertion = format!(
            "{}{}",
            if needs_separator { "\n" } else { "" },
            register.text.repeat(repetitions)
        );
        updated.insert_str(insert_at, &insertion);
        let cursor = insert_at + usize::from(needs_separator);
        let tab = &mut self.tabs[self.active];
        tab.change(ctx, updated, cursor..cursor);
        tab.mode = Mode::Normal;
        tab.normal_cursor(ctx);
        self.error = format!(
            "{} 行を貼り付けました",
            register.text.lines().count() * repetitions
        );
        trace_put(format_args!("result=ok cursor_byte={cursor}"));
        Ok(())
    }

    pub(super) fn normal_put(&mut self, ctx: &Context, before: bool, count: usize) -> bool {
        let Some(register) = self.ex_register.clone() else {
            self.error = "ヤンクされた文字がありません".into();
            return true;
        };
        if register.text.is_empty() {
            self.error = "ヤンクされた文字がありません".into();
            return true;
        }
        let cursor = self.tabs[self.active].edit.selection.start;
        let text = &self.tabs[self.active].doc.text;
        if self.tabs[self.active].locked() {
            self.error = "本文は変更できません".into();
            return true;
        }
        if register.kind == RegisterKind::Character {
            let (_, end) = super::input::bounds(text, cursor);
            let insert_at = if before {
                cursor
            } else if cursor < end {
                super::input::next(text, cursor)
            } else {
                end
            };
            let insertion = register.text.repeat(count);
            let mut updated = text.clone();
            updated.insert_str(insert_at, &insertion);
            let tab = &mut self.tabs[self.active];
            tab.change(ctx, updated, insert_at..insert_at);
            tab.mode = Mode::Normal;
            tab.normal_cursor(ctx);
            tab.last_change = Some(NormalChange::Put {
                before,
                count,
                register,
            });
            self.error = format!("{} 文字を貼り付けました", insertion.chars().count());
            return true;
        }
        let line = text[..cursor].bytes().filter(|byte| *byte == b'\n').count();
        trace_put(format_args!(
            "normal command={} cursor_byte={} text_bytes={} computed_line={}",
            if before { "P" } else { "p" },
            cursor,
            text.len(),
            line + 1
        ));
        if let Err(error) = self.put_lines(ctx, line, before, &register, count) {
            trace_put(format_args!("normal-error={error}"));
            self.error = error;
        } else {
            self.tabs[self.active].last_change = Some(NormalChange::Put {
                before,
                count,
                register,
            });
        }
        true
    }

    pub(super) fn normal_put_with_register(
        &mut self,
        ctx: &Context,
        before: bool,
        count: usize,
        register: Register,
    ) -> bool {
        let current = self.ex_register.replace(register);
        let handled = self.normal_put(ctx, before, count);
        self.ex_register = current;
        if handled {
            // Repeated puts keep the original change and its register snapshot.
            if let Some(NormalChange::Put {
                before: old_before,
                count: old_count,
                register: old_register,
            }) = self.tabs[self.active].last_change.clone()
            {
                self.tabs[self.active].last_change = Some(NormalChange::Put {
                    before: old_before,
                    count: old_count,
                    register: old_register,
                });
            }
        }
        handled
    }
}
