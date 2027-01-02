use super::*;

pub(super) fn c_layout_job(text: &str, font: FontId, _wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob {
        wrap: eframe::egui::text::TextWrapping {
            max_width: f32::INFINITY,
            ..Default::default()
        },
        ..Default::default()
    };
    let bytes = text.as_bytes();
    let mut pos = 0;
    let mut plain_start = 0;
    let mut in_block_comment = false;
    let mut in_attribute = false;

    while pos < bytes.len() {
        if in_block_comment {
            if starts(bytes, pos, b"*/") {
                pos += 2;
                append(&mut job, &text[plain_start..pos], Kind::BlockComment, &font);
                plain_start = pos;
                in_block_comment = false;
            } else {
                let ch = text[pos..].chars().next().unwrap();
                pos += ch.len_utf8();
                if ch == '\n' {
                    append(&mut job, &text[plain_start..pos], Kind::BlockComment, &font);
                    plain_start = pos;
                }
            }
            continue;
        }

        if pos == 0 || bytes[pos - 1] == b'\n' {
            let line_end = bytes[pos..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(bytes.len(), |offset| pos + offset);
            let first = text[pos..line_end]
                .char_indices()
                .find(|(_, ch)| !ch.is_whitespace())
                .map(|(offset, _)| pos + offset);
            if first.is_some_and(|index| bytes[index] == b'#') {
                let mut logical_end = line_end;
                while logical_end > pos && bytes[logical_end - 1] == b'\\' {
                    if logical_end == bytes.len() {
                        break;
                    }
                    logical_end = bytes[logical_end + 1..]
                        .iter()
                        .position(|byte| *byte == b'\n')
                        .map_or(bytes.len(), |offset| logical_end + 1 + offset);
                }
                append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
                append(&mut job, &text[pos..logical_end], Kind::Preprocessor, &font);
                plain_start = logical_end;
                pos = logical_end;
                continue;
            }
        }

        if starts(bytes, pos, b"//") {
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
        if starts(bytes, pos, b"/*") {
            append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
            in_block_comment = true;
            plain_start = pos;
            pos += 2;
            continue;
        }

        if starts(bytes, pos, b"[[") {
            in_attribute = true;
            pos += 2;
            continue;
        }
        if in_attribute && starts(bytes, pos, b"]]") {
            in_attribute = false;
            pos += 2;
            continue;
        }

        let current = text[pos..].chars().next().unwrap();
        if current == '"' || current == '\'' {
            let quote = current;
            let mut literal_start = pos;
            if literal_start >= 2
                && bytes[literal_start - 1] == b'8'
                && bytes[literal_start - 2] == b'u'
            {
                literal_start -= 2;
            } else if literal_start > 0 && b"uUL".contains(&bytes[literal_start - 1]) {
                literal_start -= 1;
            }
            if literal_start < pos
                && literal_start > 0
                && is_ident_continue(text[literal_start - 1..].chars().next().unwrap())
            {
                literal_start = pos;
            }
            append(
                &mut job,
                &text[plain_start..literal_start],
                Kind::Plain,
                &font,
            );
            let end = quoted_end(text, pos, quote, false);
            append(
                &mut job,
                &text[literal_start..end],
                if quote == '\'' {
                    Kind::Character
                } else {
                    Kind::String
                },
                &font,
            );
            plain_start = end;
            pos = end;
            continue;
        }

        if is_ident_start(current) {
            let start = pos;
            pos += current.len_utf8();
            while pos < bytes.len() {
                let ch = text[pos..].chars().next().unwrap();
                if !is_ident_continue(ch) {
                    break;
                }
                pos += ch.len_utf8();
            }
            if !in_attribute && C23_KEYWORDS.contains(&&text[start..pos]) {
                append(&mut job, &text[plain_start..start], Kind::Plain, &font);
                append(&mut job, &text[start..pos], Kind::Keyword, &font);
                plain_start = pos;
            }
            continue;
        }

        let operator_length = operator_len(bytes, pos, C_OPERATORS);
        if operator_length > 0 {
            let is_ellipsis = current == '.' && starts(bytes, pos, b"...");
            let is_number_point = current == '.'
                && (pos > 0 && bytes[pos - 1].is_ascii_digit()
                    || bytes.get(pos + 1).is_some_and(u8::is_ascii_digit));
            if !is_ellipsis && !is_number_point {
                append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
                let end = pos + operator_length;
                append(&mut job, &text[pos..end], Kind::Operator, &font);
                plain_start = end;
                pos = end;
                continue;
            }
        }
        pos += current.len_utf8();
    }
    append(&mut job, &text[plain_start..], Kind::Plain, &font);
    job
}
