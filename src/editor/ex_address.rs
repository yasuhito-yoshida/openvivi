use super::Editor;
use std::ops::Range;

pub(super) fn line_count(text: &str) -> usize {
    text.split_inclusive('\n').count().max(1)
}

pub(super) fn line_start(text: &str, line: usize) -> usize {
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

pub(super) fn word_spans(text: &str, start: usize, end: usize) -> Vec<Range<usize>> {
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

pub(super) fn operator_range(
    text: &str,
    cursor: usize,
    motion: char,
    count: usize,
) -> Option<Range<usize>> {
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

pub(super) fn parse_range<'a>(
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
