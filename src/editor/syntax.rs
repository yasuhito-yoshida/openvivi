use eframe::egui::{Color32, FontId, TextFormat, text::LayoutJob};
use std::path::Path;

const KEYWORD_COLOR: Color32 = Color32::from_rgb(0, 80, 180);
const COMMENT_COLOR: Color32 = Color32::from_rgb(0, 112, 64);
const STRING_COLOR: Color32 = Color32::from_rgb(163, 21, 21);

const C23_KEYWORDS: &[&str] = &[
    "auto",
    "break",
    "case",
    "char",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extern",
    "float",
    "for",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "register",
    "restrict",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "struct",
    "switch",
    "typedef",
    "union",
    "unsigned",
    "void",
    "volatile",
    "while",
    "_Alignas",
    "_Alignof",
    "_Atomic",
    "_Bool",
    "_Complex",
    "_Generic",
    "_Imaginary",
    "_Noreturn",
    "_Static_assert",
    "_Thread_local",
    "alignas",
    "alignof",
    "bool",
    "constexpr",
    "false",
    "nullptr",
    "static_assert",
    "thread_local",
    "true",
    "typeof",
    "typeof_unqual",
    "_BitInt",
    "_Decimal32",
    "_Decimal64",
    "_Decimal128",
];

const PYTHON_KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

const BASH_RESERVED: &[&str] = &[
    "!", "[[", "]]", "{", "}", "case", "coproc", "do", "done", "elif", "else", "esac", "fi", "for",
    "function", "if", "in", "select", "then", "time", "until", "while",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Plain,
    Keyword,
    Comment,
    String,
}

fn append(job: &mut LayoutJob, text: &str, kind: Kind, font: &FontId) {
    if text.is_empty() {
        return;
    }
    let color = match kind {
        Kind::Plain => Color32::BLACK,
        Kind::Keyword => KEYWORD_COLOR,
        Kind::Comment => COMMENT_COLOR,
        Kind::String => STRING_COLOR,
    };
    job.append(
        text,
        0.,
        TextFormat {
            font_id: font.clone(),
            color,
            ..Default::default()
        },
    );
}

fn is_ident_start(ch: char) -> bool {
    ch == '_' || ch.is_alphabetic()
}

fn is_ident_continue(ch: char) -> bool {
    ch == '_' || ch.is_alphanumeric()
}

fn starts(bytes: &[u8], at: usize, pattern: &[u8]) -> bool {
    bytes.get(at..at + pattern.len()) == Some(pattern)
}

fn layout() -> LayoutJob {
    LayoutJob {
        wrap: eframe::egui::text::TextWrapping {
            max_width: f32::INFINITY,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn identifier(text: &str, start: usize) -> usize {
    let mut end = start;
    for (offset, ch) in text[start..].char_indices() {
        if offset == 0 {
            if !is_ident_start(ch) {
                return start;
            }
        } else if !is_ident_continue(ch) {
            return start + offset;
        }
        end = start + offset + ch.len_utf8();
    }
    end
}

fn quoted_end(text: &str, start: usize, quote: char, triple: bool) -> usize {
    let bytes = text.as_bytes();
    let width = if triple { 3 } else { 1 };
    let mut pos = start + quote.len_utf8() * width;
    while pos < bytes.len() {
        if bytes[pos] == b'\\' {
            pos += 1;
            if pos < bytes.len() {
                pos += text[pos..].chars().next().unwrap().len_utf8();
            }
            continue;
        }
        if triple && bytes.get(pos..pos + 3) == Some(&[quote as u8; 3]) {
            return pos + 3;
        }
        let ch = text[pos..].chars().next().unwrap();
        pos += ch.len_utf8();
        if !triple && ch == quote {
            break;
        }
        if !triple && ch == '\n' {
            break;
        }
    }
    pos
}

fn python_layout_job(text: &str, font: FontId) -> LayoutJob {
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
            pos += ch.len_utf8();
        }
    }
    append(&mut job, &text[plain_start..], Kind::Plain, &font);
    job
}

fn bash_layout_job(text: &str, font: FontId) -> LayoutJob {
    let mut job = layout();
    let bytes = text.as_bytes();
    let mut pos = 0;
    let mut plain_start = 0;
    let mut command_position = true;
    let mut case_needs_in = false;
    while pos < bytes.len() {
        let ch = text[pos..].chars().next().unwrap();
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
        if bytes[pos] == b';'
            || starts(bytes, pos, b"&&")
            || starts(bytes, pos, b"||")
            || bytes[pos] == b'|'
        {
            pos += if starts(bytes, pos, b"&&") || starts(bytes, pos, b"||") {
                2
            } else {
                1
            };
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
            && (command_position || (word == "in" && case_needs_in));
        if keyword {
            append(&mut job, &text[plain_start..start], Kind::Plain, &font);
            append(&mut job, word, Kind::Keyword, &font);
            plain_start = pos;
            if word == "case" {
                case_needs_in = true;
                command_position = false;
            } else if word == "in" {
                case_needs_in = false;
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
                append(&mut job, &text[plain_start..pos], Kind::Comment, &font);
                plain_start = pos;
                in_block_comment = false;
            } else {
                let ch = text[pos..].chars().next().unwrap();
                pos += ch.len_utf8();
                if ch == '\n' {
                    append(&mut job, &text[plain_start..pos], Kind::Comment, &font);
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
                append(&mut job, &text[plain_start..line_end], Kind::Plain, &font);
                plain_start = line_end;
                pos = line_end;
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
            append(&mut job, &text[plain_start..pos], Kind::Plain, &font);
            let end = quoted_end(text, pos, quote, false);
            append(&mut job, &text[pos..end], Kind::String, &font);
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
        pos += current.len_utf8();
    }
    append(&mut job, &text[plain_start..], Kind::Plain, &font);
    job
}

pub(super) fn source_language(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?;
    if extension.eq_ignore_ascii_case("c") || extension.eq_ignore_ascii_case("h") {
        Some("c")
    } else if extension.eq_ignore_ascii_case("py") {
        Some("python")
    } else if extension.eq_ignore_ascii_case("sh") || extension.eq_ignore_ascii_case("bash") {
        Some("bash")
    } else {
        None
    }
}

pub(super) fn source_layout_job(
    path: &Path,
    text: &str,
    font: FontId,
    wrap_width: f32,
) -> Option<LayoutJob> {
    match source_language(path)? {
        "c" => Some(c_layout_job(text, font, wrap_width)),
        "python" => Some(python_layout_job(text, font)),
        "bash" => Some(bash_layout_job(text, font)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color_at(text: &str, needle: &str, occurrence: usize) -> Color32 {
        color_in(
            c_layout_job(text, FontId::monospace(16.), 800.),
            text,
            needle,
            occurrence,
        )
    }

    fn color_in(job: LayoutJob, text: &str, needle: &str, occurrence: usize) -> Color32 {
        let offset = text.match_indices(needle).nth(occurrence).unwrap().0;
        job.sections
            .into_iter()
            .find(|section| section.byte_range.contains(&offset))
            .unwrap()
            .format
            .color
    }

    #[test]
    fn colors_c23_keywords_and_not_identifier_parts_or_case_variants() {
        let source = "int integer Int _Thread_local _Thread_localized bool boolean constexpr false nullptr typeof typeof_unqual _BitInt _Decimal32";
        assert_eq!(color_at(source, "int", 0), KEYWORD_COLOR);
        assert_eq!(color_at(source, "integer", 0), Color32::BLACK);
        assert_eq!(color_at(source, "Int", 0), Color32::BLACK);
        assert_eq!(color_at(source, "_Thread_local", 0), KEYWORD_COLOR);
        assert_eq!(color_at(source, "_Thread_localized", 0), Color32::BLACK);
        for word in [
            "bool",
            "constexpr",
            "false",
            "nullptr",
            "typeof",
            "typeof_unqual",
            "_BitInt",
            "_Decimal32",
        ] {
            assert_eq!(color_at(source, word, 0), KEYWORD_COLOR, "{word}");
        }
        assert_eq!(color_at(source, "boolean", 0), Color32::BLACK);
    }

    #[test]
    fn attribute_tokens_are_not_colored_as_keywords() {
        let source = "[[deprecated, maybe_unused]] int value;";
        assert_eq!(color_at(source, "deprecated", 0), Color32::BLACK);
        assert_eq!(color_at(source, "int", 0), KEYWORD_COLOR);
    }

    #[test]
    fn comments_override_keywords_and_continue_across_lines() {
        let source = "int x; // return\n/* int\nreturn */ void y;";
        assert_eq!(color_at(source, "// return", 0), COMMENT_COLOR);
        assert_eq!(color_at(source, "int", 1), COMMENT_COLOR);
        assert_eq!(color_at(source, "return", 1), COMMENT_COLOR);
        assert_eq!(color_at(source, "void", 0), KEYWORD_COLOR);
    }

    #[test]
    fn strings_and_preprocessor_lines_are_not_highlighted() {
        let source = "const char *s = \"int // text\";\n#define X int // plain";
        assert_eq!(color_at(source, "int // text", 0), STRING_COLOR);
        assert_eq!(color_at(source, "int", 1), Color32::BLACK);
        assert_eq!(color_at(source, "// plain", 0), Color32::BLACK);
        assert_eq!(color_at(source, "const", 0), KEYWORD_COLOR);
    }

    #[test]
    fn python_keywords_comments_strings_and_soft_keywords_are_distinguished() {
        let source = "async def café(x):\n    return x # if\ntext = \"if # not comment\"\n\"\"\"# text\nif\"\"\"\nmatch = case + type + _";
        let job = python_layout_job(source, FontId::monospace(16.));
        assert_eq!(color_in(job.clone(), source, "async", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job.clone(), source, "return", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job.clone(), source, "# if", 0), COMMENT_COLOR);
        assert_eq!(
            color_in(job.clone(), source, "if # not comment", 0),
            STRING_COLOR
        );
        assert_eq!(color_in(job.clone(), source, "# text", 0), STRING_COLOR);
        assert_eq!(color_in(job.clone(), source, "match", 0), Color32::BLACK);
        assert_eq!(color_in(job.clone(), source, "case", 0), Color32::BLACK);
        assert_eq!(color_in(job, source, "type", 0), Color32::BLACK);
    }

    #[test]
    fn bash_keywords_require_command_positions_and_comments_are_ignored() {
        let source = "if true; then echo 'if # text'; fi\nvalue=if # while\ncase $x in\n  a) echo ok ;;\nesac";
        let job = bash_layout_job(source, FontId::monospace(16.));
        assert_eq!(color_in(job.clone(), source, "if", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job.clone(), source, "then", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job.clone(), source, "fi", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job.clone(), source, "if", 1), STRING_COLOR);
        assert_eq!(color_in(job.clone(), source, "if # text", 0), STRING_COLOR);
        assert_eq!(color_in(job.clone(), source, "# while", 0), COMMENT_COLOR);
        assert_eq!(color_in(job.clone(), source, "in", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job, source, "esac", 0), KEYWORD_COLOR);
    }

    #[test]
    fn supported_source_extensions_select_their_lexer() {
        assert_eq!(source_language(Path::new("a.c")), Some("c"));
        assert_eq!(source_language(Path::new("a.H")), Some("c"));
        assert_eq!(source_language(Path::new("a.PY")), Some("python"));
        assert_eq!(source_language(Path::new("a.sh")), Some("bash"));
        assert_eq!(source_language(Path::new("a.BASH")), Some("bash"));
        assert_eq!(source_language(Path::new("a.txt")), None);
        assert_eq!(source_language(Path::new("untitled")), None);
    }
}
