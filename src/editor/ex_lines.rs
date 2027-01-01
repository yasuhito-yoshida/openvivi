use super::{Editor, Mode, Register, RegisterKind, tabs::NormalChange};
use eframe::egui::Context;
use std::{ops::Range, sync::LazyLock};

static PUT_TRACE_ENABLED: LazyLock<bool> =
    LazyLock::new(|| std::env::var("OPENVIVI_PUT_TRACE").as_deref() == Ok("enabled"));

fn trace_put(message: std::fmt::Arguments<'_>) {
    if *PUT_TRACE_ENABLED {
        eprintln!("[PUT] {message}");
    }
}

fn line_count(text: &str) -> usize {
    text.split_inclusive('\n').count().max(1)
}

fn line_start(text: &str, line: usize) -> usize {
    if line == 0 {
        return 0;
    }
    text.match_indices('\n')
        .nth(line - 1)
        .map_or(text.len(), |(i, _)| i + 1)
}

fn word_class(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

fn word_spans(text: &str, start: usize, end: usize) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut current: Option<(u8, usize, usize)> = None;
    for (offset, c) in text[start..end].char_indices() {
        let at = start + offset;
        let next = at + c.len_utf8();
        let class = word_class(c);
        if class == 0 {
            if let Some((_, a, b)) = current.take() {
                spans.push(a..b);
            }
            continue;
        }
        match current {
            Some((old_class, a, _)) if old_class == class => current = Some((class, a, next)),
            Some((_, a, b)) => {
                spans.push(a..b);
                current = Some((class, at, next));
            }
            None => current = Some((class, at, next)),
        }
    }
    if let Some((_, a, b)) = current {
        spans.push(a..b);
    }
    spans
}

fn operator_range(text: &str, cursor: usize, motion: char, count: usize) -> Option<Range<usize>> {
    if count == 0 {
        return None;
    }
    let (line_start, line_end) = super::input::bounds(text, cursor);
    match motion {
        '0' => (cursor > line_start).then_some(line_start..cursor),
        '$' => (cursor < line_end).then_some(cursor..line_end),
        'h' => {
            let mut start = cursor;
            for _ in 0..count {
                if start == line_start {
                    return None;
                }
                start = super::input::prev(text, start);
            }
            Some(start..cursor)
        }
        'l' => {
            if cursor >= line_end {
                return None;
            }
            let mut end = cursor;
            for _ in 0..count {
                if end >= line_end {
                    break;
                }
                end = super::input::next(text, end);
            }
            Some(cursor..end)
        }
        'w' => {
            let spans = word_spans(text, line_start, line_end);
            let current = spans
                .iter()
                .position(|span| span.start <= cursor && cursor < span.end);
            let next_index = match current {
                Some(index) => index.checked_add(count)?,
                None => match spans.iter().position(|span| span.start >= cursor) {
                    Some(index) => index.checked_add(count - 1)?,
                    None => return (line_end > cursor).then_some(cursor..line_end),
                },
            };
            let end = spans.get(next_index).map_or(line_end, |span| span.start);
            (end > cursor).then_some(cursor..end)
        }
        'e' => {
            let spans = word_spans(text, line_start, line_end);
            let first = spans
                .iter()
                .position(|span| span.start <= cursor && cursor < span.end)
                .or_else(|| spans.iter().position(|span| span.start >= cursor))?;
            let index = first.checked_add(count - 1)?;
            let end = spans.get(index)?.end;
            (end > cursor).then_some(cursor..end)
        }
        'b' => {
            let spans = word_spans(text, line_start, line_end);
            let previous = spans
                .iter()
                .position(|span| span.start <= cursor && cursor < span.end)
                .filter(|index| cursor > spans[*index].start)
                .or_else(|| spans.iter().rposition(|span| span.end <= cursor))?;
            let index = previous.checked_sub(count - 1)?;
            let start = spans.get(index)?.start;
            (start < cursor).then_some(start..cursor)
        }
        _ => None,
    }
}

fn parse_address(editor: &Editor, text: &str, offset: &mut usize) -> Result<usize, String> {
    let current_text = &editor.tabs[editor.active].doc.text;
    let count = line_count(current_text);
    let current = current_text[..editor.tabs[editor.active].edit.selection.start]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        .min(count - 1);
    let bytes = text.as_bytes();
    let start = *offset;
    let mut value = match bytes.get(*offset).copied() {
        Some(b'.') => {
            *offset += 1;
            current
        }
        Some(b'$') => {
            *offset += 1;
            count - 1
        }
        Some(b'\'') => {
            let name = text[*offset + 1..]
                .chars()
                .next()
                .ok_or("マーク名を指定してください")?;
            if !name.is_ascii_alphabetic() {
                return Err("マーク名は英字1文字です".into());
            }
            *offset += 1 + name.len_utf8();
            editor.resolve_mark_line(name)?
        }
        Some(b'+') | Some(b'-') => current,
        Some(byte) if byte.is_ascii_digit() => {
            let number_start = *offset;
            while bytes.get(*offset).is_some_and(u8::is_ascii_digit) {
                *offset += 1;
            }
            let number = text[number_start..*offset]
                .parse::<usize>()
                .map_err(|_| "行番号が不正です")?;
            if number == 0 || number > count {
                return Err("行番号が範囲外です".into());
            }
            number - 1
        }
        _ => return Err("行アドレスが不正です".into()),
    };
    let mut relative = false;
    while let Some(sign @ (b'+' | b'-')) = bytes.get(*offset).copied() {
        relative = true;
        *offset += 1;
        let n_start = *offset;
        while bytes.get(*offset).is_some_and(u8::is_ascii_digit) {
            *offset += 1;
        }
        let amount = if n_start == *offset {
            1
        } else {
            text[n_start..*offset]
                .parse::<usize>()
                .map_err(|_| "相対行数が不正です")?
        };
        value = if sign == b'+' {
            value.checked_add(amount).ok_or("行範囲が不正です")?
        } else {
            value.checked_sub(amount).ok_or("行範囲が不正です")?
        };
    }
    if value >= count {
        return Err("行番号が範囲外です".into());
    }
    if *offset == start || (relative && *offset == start) {
        Err("行アドレスが不正です".into())
    } else {
        Ok(value)
    }
}

fn has_address_start(text: &str) -> bool {
    matches!(
        text.as_bytes().first(),
        Some(b'%' | b'.' | b'$' | b'\'' | b'+' | b'-' | b'0'..=b'9')
    )
}

fn is_yank_or_put(command: &str) -> bool {
    let name = command
        .split_once(char::is_whitespace)
        .map_or(command, |(name, _)| name);
    matches!(name, "y" | "yank" | "pu" | "put")
}

fn parse_range<'a>(
    editor: &Editor,
    command: &'a str,
) -> Result<(Range<usize>, &'a str, bool), String> {
    let text = &editor.tabs[editor.active].doc.text;
    let count = line_count(text);
    let current = text[..editor.tabs[editor.active].edit.selection.start]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        .min(count - 1);
    if let Some(rest) = command.strip_prefix('%') {
        return Ok((0..count, rest.trim_start(), true));
    }
    if !has_address_start(command) {
        return Ok((current..current + 1, command, false));
    }
    let mut offset = 0;
    let first = parse_address(editor, command, &mut offset)?;
    let last = if command.as_bytes().get(offset) == Some(&b',') {
        offset += 1;
        let rest = command[offset..].trim_start();
        if is_yank_or_put(rest) {
            offset = command.len() - rest.len();
            current
        } else {
            while command
                .as_bytes()
                .get(offset)
                .is_some_and(u8::is_ascii_whitespace)
            {
                offset += 1;
            }
            parse_address(editor, command, &mut offset)?
        }
    } else {
        first
    };
    if first > last {
        return Err("行範囲が逆順です".into());
    }
    Ok((first..last + 1, command[offset..].trim_start(), true))
}

impl Editor {
    fn resolve_mark_line(&self, name: char) -> Result<usize, String> {
        let tab = &self.tabs[self.active];
        let byte = if name.is_ascii_lowercase() {
            tab.marks
                .get(&name)
                .copied()
                .ok_or_else(|| format!("マーク '{name}' は登録されていません"))?
        } else {
            let mark = self
                .file_marks
                .get(&name)
                .ok_or_else(|| format!("マーク '{name}' は登録されていません"))?;
            let path = tab.doc.path().ok_or("別文書のマークは範囲に使えません")?;
            let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
            if path != mark.path {
                return Err("別文書のマークは範囲に使えません".into());
            }
            tab.marks
                .get(&name)
                .copied()
                .ok_or("マーク位置が無効です")?
        };
        Ok(tab.doc.text[..byte.min(tab.doc.text.len())]
            .bytes()
            .filter(|b| *b == b'\n')
            .count())
    }

    pub(super) fn ex_yank_put(&mut self, ctx: &Context, input: &str) -> Result<bool, String> {
        let (range, command, _explicit_range) = parse_range(self, input)?;
        let (name, argument) = command
            .split_once(char::is_whitespace)
            .unwrap_or((command, ""));
        let operation = match name {
            "y" | "yank" if argument.trim().is_empty() => "yank",
            "pu" | "put" if argument.trim().is_empty() => "put",
            _ => return Ok(false),
        };
        let text = self.tabs[self.active].doc.text.clone();
        let count = line_count(&text);
        if range.start >= count || range.end > count || range.is_empty() {
            return Err("行範囲が不正です".into());
        }
        if operation == "yank" {
            let start = line_start(&text, range.start);
            let end = if range.end < count {
                line_start(&text, range.end)
            } else {
                text.len()
            };
            let mut register = text[start..end].to_owned();
            if !register.ends_with('\n') {
                register.push('\n');
            }
            self.ex_register = Some(Register {
                text: register,
                kind: RegisterKind::Line,
            });
            self.error = format!("{} 行をヤンクしました", range.len());
            return Ok(true);
        }
        let mut register = self
            .ex_register
            .clone()
            .filter(|register| !register.text.is_empty())
            .ok_or("ヤンクされた行がありません")?;
        if register.kind == RegisterKind::Character && !register.text.ends_with('\n') {
            register.text.push('\n');
        }
        register.kind = RegisterKind::Line;
        self.put_lines(ctx, range.end - 1, false, &register, 1)?;
        Ok(true)
    }

    fn put_lines(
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

    fn normal_operator_apply(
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

    pub(super) fn normal_repeat(&mut self, ctx: &Context, count: Option<usize>) -> bool {
        let Some(change) = self.tabs[self.active].last_change.clone() else {
            self.error = "繰り返す変更がありません".into();
            return true;
        };
        match change {
            NormalChange::Delete { count: previous } => {
                self.normal_delete(ctx, count.unwrap_or(previous))
            }
            NormalChange::Put {
                before,
                count: previous,
                register,
            } => self.normal_put_with_register(ctx, before, count.unwrap_or(previous), register),
            NormalChange::Operator {
                kind,
                motion,
                count: previous,
                inserted,
            } => self.normal_operator_apply(
                ctx,
                kind,
                motion,
                count.unwrap_or(previous),
                (kind == super::vi::OperatorKind::Change).then_some(inserted.as_str()),
            ),
        }
    }

    fn normal_put_with_register(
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

    pub(super) fn normal_yank(&mut self, count: usize) -> Result<(), String> {
        if count == 0 {
            return Err("ヤンク行数は1以上で指定してください".into());
        }
        let text = &self.tabs[self.active].doc.text;
        let current = text[..self.tabs[self.active].edit.selection.start]
            .bytes()
            .filter(|byte| *byte == b'\n')
            .count();
        let total = line_count(text);
        trace_put(format_args!(
            "yank count={count} cursor_byte={} computed_line={} lines={total} text_bytes={}",
            self.tabs[self.active].edit.selection.start,
            current + 1,
            text.len()
        ));
        let end_line = current.checked_add(count).ok_or_else(|| {
            trace_put(format_args!("yank-result=count-overflow count={count}"));
            "ヤンク行数が大きすぎます"
        })?;
        if end_line > total {
            trace_put(format_args!(
                "yank-result=out-of-range requested_end_line={} lines={total}",
                end_line
            ));
            return Err("ヤンク範囲が文書末尾を越えています".into());
        }
        let start = line_start(text, current);
        let end = if end_line < total {
            line_start(text, end_line)
        } else {
            text.len()
        };
        let mut register = text[start..end].to_owned();
        if !register.ends_with('\n') {
            register.push('\n');
        }
        self.ex_register = Some(Register {
            text: register,
            kind: RegisterKind::Line,
        });
        trace_put(format_args!(
            "yank-result=ok register_bytes={} register_lines={count}",
            self.ex_register
                .as_ref()
                .map_or(0, |register| register.text.len())
        ));
        self.error = format!("{count} 行をヤンクしました");
        Ok(())
    }

    pub(super) fn normal_yank_key(&mut self, value: char) -> bool {
        let Some(wait) = self.vi.yank_wait.take() else {
            if value == 'y' {
                self.vi.yank_wait = Some(super::vi::YankWait::Confirm(1));
                self.error = "yankを実行するにはyを続けて入力".into();
                return true;
            }
            if ('1'..='9').contains(&value) {
                self.vi.yank_wait = Some(super::vi::YankWait::Count(value.to_string()));
                self.error = format!("ヤンク行数: {value}");
                return true;
            }
            return false;
        };
        match wait {
            super::vi::YankWait::Count(mut digits) => {
                if value.is_ascii_digit() {
                    digits.push(value);
                    if digits.parse::<usize>().is_err() {
                        self.error = "ヤンク行数の数値が大きすぎます".into();
                        self.vi.yank_wait = Some(super::vi::YankWait::Invalid);
                    } else {
                        self.error = format!("ヤンク行数: {digits}");
                        self.vi.yank_wait = Some(super::vi::YankWait::Count(digits));
                    }
                } else if value == 'y' {
                    match digits.parse::<usize>() {
                        Ok(count) => {
                            self.vi.yank_wait = Some(super::vi::YankWait::Confirm(count));
                            self.error = "yankを実行するにはyを続けて入力".into();
                        }
                        Err(_) => self.error = "ヤンク行数の数値が大きすぎます".into(),
                    }
                } else {
                    self.error = "件数付きyankは {count}yy で指定してください".into();
                }
            }
            super::vi::YankWait::Confirm(count) => {
                if value == 'y' {
                    if let Err(error) = self.normal_yank(count) {
                        self.error = error;
                    }
                } else {
                    self.error = "yankは取り消されました。{count}yy と入力してください".into();
                }
            }
            super::vi::YankWait::Invalid => {
                if value == 'y' {
                    self.vi.yank_wait = Some(super::vi::YankWait::InvalidY);
                    self.error = "ヤンク行数の数値が大きすぎます".into();
                } else if !value.is_ascii_digit() {
                    self.vi.yank_wait = None;
                    self.error = "ヤンク行数の数値が大きすぎます".into();
                } else {
                    self.vi.yank_wait = Some(super::vi::YankWait::Invalid);
                }
            }
            super::vi::YankWait::InvalidY => {
                self.vi.yank_wait = None;
                self.error = "ヤンク行数の数値が大きすぎます".into();
            }
        }
        true
    }

    pub(super) fn cancel_yank_wait(&mut self) -> bool {
        if self.vi.yank_wait.take().is_some() {
            self.error.clear();
            true
        } else {
            false
        }
    }

    pub(super) fn normal_count_digit(&mut self, value: char) -> bool {
        if !value.is_ascii_digit() || (value == '0' && self.vi.normal_count.is_none()) {
            return false;
        }
        let mut digits = self.vi.normal_count.take().unwrap_or_default();
        if digits == "!" {
            self.vi.normal_count = Some(digits);
            return true;
        }
        digits.push(value);
        if digits.parse::<usize>().is_err() {
            self.vi.normal_count = Some("!".into());
            self.error = "コマンド件数の数値が大きすぎます".into();
        } else {
            self.vi.normal_count = Some(digits);
        }
        true
    }

    pub(super) fn take_normal_count(&mut self) -> Result<Option<usize>, ()> {
        match self.vi.normal_count.take() {
            None => Ok(None),
            Some(value) if value == "!" => {
                self.error = "コマンド件数の数値が大きすぎます".into();
                Err(())
            }
            Some(value) => value.parse::<usize>().map(Some).map_err(|_| {
                self.error = "コマンド件数の数値が大きすぎます".into();
            }),
        }
    }

    pub(super) fn cancel_normal_count(&mut self) -> bool {
        if self.vi.normal_count.take().is_some() {
            self.error.clear();
            true
        } else {
            false
        }
    }
}
