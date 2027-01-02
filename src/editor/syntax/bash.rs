use super::*;

fn command_substitution_end(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let mut pos = start;
    let mut depth = 0usize;
    let mut quote = None;
    let mut escaped = false;
    while pos < bytes.len() {
        let byte = bytes[pos];
        if let Some(active_quote) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' && active_quote != b'\'' {
                escaped = true;
            } else if byte == active_quote {
                quote = None;
            }
            pos += 1;
            continue;
        }
        if byte == b'\\' {
            escaped = true;
            pos += 1;
            continue;
        }
        if matches!(byte, b'\'' | b'"' | b'`') {
            quote = Some(byte);
            pos += 1;
            continue;
        }
        if starts(bytes, pos, b"$(") {
            depth += 1;
            pos += 2;
            continue;
        }
        if byte == b'(' {
            depth += 1;
        } else if byte == b')' {
            depth = depth.saturating_sub(1);
            pos += 1;
            if depth == 0 {
                return pos;
            }
            continue;
        }
        pos += 1;
    }
    bytes.len()
}

pub(super) fn bash_layout_job(text: &str, font: FontId) -> LayoutJob {
    let mut job = layout();
    let bytes = text.as_bytes();
    let mut pos = 0;
    let mut plain_start = 0;
    let mut command_position = true;
    let mut case_needs_in = false;
    let mut loop_needs_in = false;
    while pos < bytes.len() {
        let ch = text[pos..].chars().next().unwrap();
        if starts(bytes, pos, b"$(") {
            pos = command_substitution_end(text, pos);
            command_position = false;
            continue;
        }
        if ch == '\'' || ch == '"' || ch == '`' {
            let end = quoted_end(text, pos, ch, false);
            if ch != '`' {
                append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
                append(&mut job, &text[pos..end], Kind::String, &font);
                plain_start = end;
            }
            pos = end;
            command_position = false;
            continue;
        }
        if ch == '#'
            && (pos == 0
                || bytes[pos - 1].is_ascii_whitespace()
                || b";|&()".contains(&bytes[pos - 1]))
        {
            let end = bytes[pos..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(bytes.len(), |offset| pos + offset);
            append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
            append(&mut job, &text[pos..end], Kind::Comment, &font);
            plain_start = end;
            pos = end;
            continue;
        }
        if ch.is_whitespace() {
            if ch == '\n' {
                command_position = true;
            }
            pos += ch.len_utf8();
            continue;
        }
        if bytes[pos] == b'(' || bytes[pos] == b')' {
            pos += 1;
            command_position = true;
            continue;
        }
        if starts(bytes, pos, b"[[") || starts(bytes, pos, b"]]") {
            let end = pos + 2;
            if BASH_RESERVED.contains(&&text[pos..end]) {
                append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
                append(&mut job, &text[pos..end], Kind::Keyword, &font);
                plain_start = end;
            }
            pos = end;
            command_position = false;
            continue;
        }
        let operator_length = operator_len(bytes, pos, BASH_OPERATORS);
        if operator_length > 0 {
            append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
            let end = pos + operator_length;
            append(&mut job, &text[pos..end], Kind::Operator, &font);
            plain_start = end;
            if matches!(
                &text[pos..end],
                ";" | ";;" | ";&" | ";;&" | "&&" | "||" | "|" | "|&" | "&"
            ) {
                command_position = true;
            }
            pos = end;
            continue;
        }
        if ch == '{' || ch == '}' {
            let end = pos + 1;
            append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
            append(&mut job, &text[pos..end], Kind::Keyword, &font);
            plain_start = end;
            pos = end;
            command_position = ch == '{';
            continue;
        }
        let start = pos;
        let mut quoted_in_word = false;
        while pos < bytes.len() {
            if starts(bytes, pos, b"$(") {
                pos = command_substitution_end(text, pos);
                quoted_in_word = true;
                continue;
            }
            let current = text[pos..].chars().next().unwrap();
            if current.is_whitespace() || b";|&(){}<>".contains(&bytes[pos]) {
                break;
            }
            if current == '\\' && pos + 1 < bytes.len() {
                pos += 1 + text[pos + 1..].chars().next().unwrap().len_utf8();
            } else if current == '\'' || current == '"' || current == '`' {
                let end = quoted_end(text, pos, current, false);
                if current != '`' {
                    append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
                    append(&mut job, &text[pos..end], Kind::String, &font);
                    plain_start = end;
                }
                quoted_in_word = true;
                pos = end;
            } else {
                pos += current.len_utf8();
            }
        }
        if pos == start {
            pos += ch.len_utf8();
            command_position = false;
            continue;
        }
        let word = &text[start..pos];
        let keyword = !quoted_in_word
            && BASH_RESERVED.contains(&word)
            && (command_position || (word == "in" && (case_needs_in || loop_needs_in)));
        if keyword {
            append(&mut job, &text[plain_start..start], Kind::Plain, &font);
            append(&mut job, word, Kind::Keyword, &font);
            plain_start = pos;
            if word == "case" {
                case_needs_in = true;
                command_position = false;
            } else if matches!(word, "for" | "select") {
                loop_needs_in = true;
                command_position = false;
            } else if word == "in" {
                case_needs_in = false;
                loop_needs_in = false;
                command_position = true;
            } else {
                command_position = matches!(word, "if" | "then" | "else" | "elif" | "do" | "!");
            }
        } else {
            command_position = false;
        }
    }
    append(&mut job, &text[plain_start..], Kind::Plain, &font);
    job
}
