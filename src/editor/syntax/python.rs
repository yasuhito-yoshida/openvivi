use super::*;

pub(super) fn python_layout_job(text: &str, font: FontId) -> LayoutJob {
    let mut job = layout();
    let bytes = text.as_bytes();
    let mut pos = 0;
    let mut plain_start = 0;
    while pos < bytes.len() {
        let ch = text[pos..].chars().next().unwrap();
        if ch == '\'' || ch == '"' {
            append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
            let triple = bytes.get(pos..pos + 3) == Some(&[ch as u8; 3]);
            let end = quoted_end(text, pos, ch, triple);
            append(&mut job, &text[pos..end], Kind::String, &font);
            plain_start = end;
            pos = end;
            continue;
        }
        if ch == '#' {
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
        if is_ident_start(ch) {
            let end = identifier(text, pos);
            if PYTHON_KEYWORDS.contains(&&text[pos..end]) {
                append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
                append(&mut job, &text[pos..end], Kind::Keyword, &font);
                plain_start = end;
            }
            pos = end;
        } else {
            let operator_length = operator_len(bytes, pos, PYTHON_OPERATORS);
            if operator_length > 0 {
                append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
                let end = pos + operator_length;
                append(&mut job, &text[pos..end], Kind::Operator, &font);
                plain_start = end;
                pos = end;
                continue;
            }
            pos += ch.len_utf8();
        }
    }
    append(&mut job, &text[plain_start..], Kind::Plain, &font);
    job
}
