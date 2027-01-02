use eframe::egui::{Color32, FontId, TextFormat, text::LayoutJob};
use std::path::Path;

const KEYWORD_COLOR: Color32 = Color32::from_rgb(0, 80, 180);
const COMMENT_COLOR: Color32 = Color32::from_rgb(0, 112, 64);
const BLOCK_COMMENT_COLOR: Color32 = Color32::from_rgb(0, 128, 80);
const STRING_COLOR: Color32 = Color32::from_rgb(163, 21, 21);
const CHARACTER_COLOR: Color32 = Color32::from_rgb(128, 64, 160);
const PREPROCESSOR_COLOR: Color32 = Color32::from_rgb(0, 128, 128);
const OPERATOR_COLOR: Color32 = Color32::from_rgb(194, 96, 0);

const C_OPERATORS: &[&str] = &[
    ">>=", "<<=", "++", "--", "->", "&&", "||", "<<", ">>", "<=", ">=", "==", "!=", "+=", "-=",
    "*=", "/=", "%=", "&=", "|=", "^=", "+", "-", "*", "/", "%", "=", "<", ">", "&", "|", "^", "~",
    "!", "?", ":", ".", ",",
];

const PYTHON_OPERATORS: &[&str] = &[
    "**=", "//=", "<<=", ">>=", "**", "//", "<<", ">>", "<=", ">=", "==", "!=", "+=", "-=", "*=",
    "/=", "%=", "@=", "&=", "|=", "^=", "->", ":=", "+", "-", "*", "/", "%", "@", "&", "|", "^",
    "~", "<", ">", "=",
];

const BASH_OPERATORS: &[&str] = &[
    ";;&", "&>>", "<<<", ";;", ";&", "&&", "||", "|&", ">>", "<<", "<>", ">|", "<&", ">&", "&>",
    ";", "|", "&", ">", "<",
];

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
    BlockComment,
    String,
    Character,
    Preprocessor,
    Operator,
}

pub(super) fn default_colors() -> [[Color32; 7]; 3] {
    let base = [
        KEYWORD_COLOR,
        COMMENT_COLOR,
        BLOCK_COMMENT_COLOR,
        STRING_COLOR,
        CHARACTER_COLOR,
        PREPROCESSOR_COLOR,
        OPERATOR_COLOR,
    ];
    [base, base, base]
}

fn append(job: &mut LayoutJob, text: &str, kind: Kind, font: &FontId) {
    if text.is_empty() {
        return;
    }
    let color = match kind {
        Kind::Plain => Color32::BLACK,
        Kind::Keyword => KEYWORD_COLOR,
        Kind::Comment => COMMENT_COLOR,
        Kind::BlockComment => BLOCK_COMMENT_COLOR,
        Kind::String => STRING_COLOR,
        Kind::Character => CHARACTER_COLOR,
        Kind::Preprocessor => PREPROCESSOR_COLOR,
        Kind::Operator => OPERATOR_COLOR,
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

fn operator_len(bytes: &[u8], at: usize, operators: &[&str]) -> usize {
    operators
        .iter()
        .find(|operator| starts(bytes, at, operator.as_bytes()))
        .map_or(0, |operator| operator.len())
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

#[cfg(test)]
pub(super) fn source_layout_job(
    path: &Path,
    text: &str,
    font: FontId,
    wrap_width: f32,
) -> Option<LayoutJob> {
    source_layout_job_for(path, None, text, font, wrap_width, &default_colors())
}

pub(super) fn source_layout_job_for(
    path: &Path,
    mode: Option<&str>,
    text: &str,
    font: FontId,
    wrap_width: f32,
    colors: &[[Color32; 7]; 3],
) -> Option<LayoutJob> {
    let language = mode.unwrap_or_else(|| source_language(path).unwrap_or("none"));
    let index = match language {
        "c" => 0,
        "python" => 1,
        "bash" => 2,
        _ => return None,
    };
    let mut job = match language {
        "c" => c::c_layout_job(text, font, wrap_width),
        "python" => python::python_layout_job(text, font),
        "bash" => bash::bash_layout_job(text, font),
        _ => return None,
    };
    for section in &mut job.sections {
        section.format.color = match section.format.color {
            KEYWORD_COLOR => colors[index][0],
            COMMENT_COLOR => colors[index][1],
            BLOCK_COMMENT_COLOR => colors[index][2],
            STRING_COLOR => colors[index][3],
            CHARACTER_COLOR => colors[index][4],
            PREPROCESSOR_COLOR => colors[index][5],
            OPERATOR_COLOR => colors[index][6],
            other => other,
        };
    }
    Some(job)
}

#[cfg(test)]
mod tests {
    use super::c::c_layout_job;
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
        assert_eq!(color_at(source, "int", 1), BLOCK_COMMENT_COLOR);
        assert_eq!(color_at(source, "return", 1), BLOCK_COMMENT_COLOR);
        assert_eq!(color_at(source, "void", 0), KEYWORD_COLOR);
    }

    #[test]
    fn strings_and_preprocessor_lines_are_not_highlighted() {
        let source = "const char *s = \"int // text\";\n#define X int // plain";
        assert_eq!(color_at(source, "int // text", 0), STRING_COLOR);
        assert_eq!(color_at(source, "int", 1), PREPROCESSOR_COLOR);
        assert_eq!(color_at(source, "// plain", 0), PREPROCESSOR_COLOR);
        assert_eq!(color_at(source, "const", 0), KEYWORD_COLOR);
    }

    #[test]
    fn c_character_constants_and_preprocessor_lines_have_distinct_colors() {
        let source = "char c = 'a'; char16_t wide = u'語'; const char *s = u8\"text\";\n#define VALUE int\\\n + 1\n";
        let job =
            source_layout_job(Path::new("sample.c"), source, FontId::monospace(12.), 400.).unwrap();
        let character = color_in(job.clone(), source, "'a'", 0);
        let directive = color_in(job.clone(), source, "#define VALUE int", 0);
        assert_ne!(character, STRING_COLOR);
        assert_eq!(color_in(job.clone(), source, "u'語'", 0), CHARACTER_COLOR);
        assert_eq!(color_in(job.clone(), source, "u8\"text\"", 0), STRING_COLOR);
        assert_eq!(color_in(job.clone(), source, "int", 0), directive);
        assert_eq!(color_in(job, source, "+ 1", 0), directive);
    }

    #[test]
    fn c_symbolic_operators_are_colored_with_comments_and_literals_winning() {
        let source = "a += b == c && !d; /* + */ char *s = \"&&\";\n#define X a + b";
        let expected = Color32::from_rgb(194, 96, 0);
        let job =
            source_layout_job(Path::new("sample.c"), source, FontId::monospace(16.), 800.).unwrap();
        assert_eq!(color_in(job.clone(), source, "+=", 0), expected);
        assert_eq!(color_in(job.clone(), source, "==", 0), expected);
        assert_eq!(color_in(job.clone(), source, "&&", 0), expected);
        assert_eq!(color_in(job.clone(), source, "!", 0), expected);
        assert_eq!(color_in(job.clone(), source, "+", 1), BLOCK_COMMENT_COLOR);
        assert_eq!(color_in(job.clone(), source, "&&", 1), STRING_COLOR);
        assert_eq!(color_in(job, source, "+", 2), PREPROCESSOR_COLOR);
    }

    #[test]
    fn c_operator_table_is_colored_and_numeric_or_ellipsis_dots_stay_plain() {
        let operators = [
            ">>=", "<<=", "++", "--", "->", "&&", "||", "<<", ">>", "<=", ">=", "==", "!=", "+=",
            "-=", "*=", "/=", "%=", "&=", "|=", "^=", "+", "-", "*", "/", "%", "=", "<", ">", "&",
            "|", "^", "~", "!", "?", ":", ".", ",",
        ];
        let source = format!("{} 3.14 ...", operators.join(" "));
        let job = source_layout_job(Path::new("sample.c"), &source, FontId::monospace(16.), 800.)
            .unwrap();
        for operator in operators {
            assert_eq!(
                color_in(job.clone(), &source, operator, 0),
                OPERATOR_COLOR,
                "{operator}"
            );
        }
        assert_eq!(color_in(job.clone(), &source, ".", 1), Color32::BLACK);
        assert_eq!(color_in(job, &source, "...", 0), Color32::BLACK);
    }

    #[test]
    fn python_keywords_comments_strings_and_soft_keywords_are_distinguished() {
        let source = "async def café(x):\n    return x # if\ntext = \"if # not comment\"\n\"\"\"# text\nif\"\"\"\nmatch = case + type + _";
        let job = python::python_layout_job(source, FontId::monospace(16.));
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
    fn python_symbolic_operators_use_longest_match_and_keep_word_operators_keywords() {
        let source = "a **= b // c := d -> e and not f # +\ns = '**= and'";
        let expected = Color32::from_rgb(194, 96, 0);
        let job = source_layout_job(Path::new("sample.py"), source, FontId::monospace(16.), 800.)
            .unwrap();
        for token in ["**=", "//", ":=", "->"] {
            assert_eq!(color_in(job.clone(), source, token, 0), expected, "{token}");
        }
        assert_eq!(color_in(job.clone(), source, "and", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job.clone(), source, "not", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job.clone(), source, "+", 0), COMMENT_COLOR);
        assert_eq!(color_in(job, source, "**=", 1), STRING_COLOR);
    }

    #[test]
    fn python_operator_table_is_colored_with_longest_matches() {
        let operators = [
            "**=", "//=", "<<=", ">>=", "**", "//", "<<", ">>", "<=", ">=", "==", "!=", "+=", "-=",
            "*=", "/=", "%=", "@=", "&=", "|=", "^=", "->", ":=", "+", "-", "*", "/", "%", "@",
            "&", "|", "^", "~", "<", ">", "=",
        ];
        let source = operators.join(" ");
        let job = source_layout_job(
            Path::new("sample.py"),
            &source,
            FontId::monospace(16.),
            800.,
        )
        .unwrap();
        for operator in operators {
            assert_eq!(
                color_in(job.clone(), &source, operator, 0),
                OPERATOR_COLOR,
                "{operator}"
            );
        }
    }

    #[test]
    fn bash_keywords_require_command_positions_and_comments_are_ignored() {
        let source = "if true; then echo 'if # text'; fi\nvalue=if # while\ncase $x in\n  a) echo ok ;;\nesac";
        let job = bash::bash_layout_job(source, FontId::monospace(16.));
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
    fn bash_for_in_and_parenthesized_command_positions_are_detected() {
        let source =
            "for item in one two; do echo $item; done\n( if true; then echo ok; fi )\nvalue=if";
        let job = bash::bash_layout_job(source, FontId::monospace(16.));
        assert_eq!(color_in(job.clone(), source, "for", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job.clone(), source, "in", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job.clone(), source, "if", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job, source, "if", 1), Color32::BLACK);
    }

    #[test]
    fn bash_background_operator_resets_position_but_substitution_stays_plain() {
        let source = "echo one & if true; then echo done; fi\nresult=$(if true; then echo if; fi)";
        let job = bash::bash_layout_job(source, FontId::monospace(16.));
        assert_eq!(color_in(job.clone(), source, "if", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job.clone(), source, "if", 1), Color32::BLACK);
        assert_eq!(color_in(job.clone(), source, "then", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job.clone(), source, "then", 1), Color32::BLACK);
        assert_eq!(color_in(job.clone(), source, "fi", 0), KEYWORD_COLOR);
        assert_eq!(color_in(job, source, "fi", 1), Color32::BLACK);
    }

    #[test]
    fn bash_control_and_redirection_operators_are_colored_without_coloring_expansions() {
        let source = "true && echo x || echo y |& cat &>out; echo $(a && b) # ||";
        let expected = Color32::from_rgb(194, 96, 0);
        let job = source_layout_job(Path::new("sample.sh"), source, FontId::monospace(16.), 800.)
            .unwrap();
        for token in ["&&", "||", "|&", "&>", ";"] {
            assert_eq!(color_in(job.clone(), source, token, 0), expected, "{token}");
        }
        assert_eq!(color_in(job.clone(), source, "&&", 1), Color32::BLACK);
        assert_eq!(color_in(job, source, "||", 1), COMMENT_COLOR);
    }

    #[test]
    fn bash_operator_table_includes_case_and_redirection_forms() {
        let operators = [
            "&&", "||", "|", "|&", "&", ";", ";;", ";&", ";;&", ">", ">>", "<", "<<", "<<<", "<>",
            ">|", "<&", ">&", "&>", "&>>",
        ];
        let source = operators.join(" ");
        let job = source_layout_job(
            Path::new("sample.sh"),
            &source,
            FontId::monospace(16.),
            800.,
        )
        .unwrap();
        for operator in operators {
            assert_eq!(
                color_in(job.clone(), &source, operator, 0),
                OPERATOR_COLOR,
                "{operator}"
            );
        }
    }

    #[test]
    fn bash_sample_fixture_matches_a16_highlighting_boundaries() {
        let source = include_str!("../../spec/syntax-bash-sample.sh");
        let background = source
            .lines()
            .find(|line| line.starts_with("true & if"))
            .unwrap();
        let background_job = bash::bash_layout_job(background, FontId::monospace(16.));
        assert_eq!(
            color_in(background_job.clone(), background, "if", 0),
            KEYWORD_COLOR
        );
        assert_eq!(
            color_in(background_job, background, "then", 0),
            KEYWORD_COLOR
        );

        let substitution = source
            .lines()
            .find(|line| line.starts_with("message=$(if"))
            .unwrap();
        let substitution_job = bash::bash_layout_job(substitution, FontId::monospace(16.));
        assert_eq!(
            color_in(substitution_job.clone(), substitution, "if", 0),
            Color32::BLACK
        );
        assert_eq!(
            color_in(substitution_job, substitution, "then", 0),
            Color32::BLACK
        );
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

    #[test]
    fn explicit_language_override_and_palette_are_used() {
        let mut colors = default_colors();
        colors[0][0] = Color32::from_rgb(80, 20, 130);
        colors[0][6] = Color32::from_rgb(180, 80, 20);
        let job = source_layout_job_for(
            Path::new("sample.txt"),
            Some("c"),
            "int value;",
            FontId::monospace(12.),
            300.,
            &colors,
        )
        .unwrap();
        assert_eq!(color_in(job, "int value;", "int", 0), colors[0][0]);
        let job = source_layout_job_for(
            Path::new("sample.txt"),
            Some("c"),
            "int + value",
            FontId::monospace(12.),
            300.,
            &colors,
        )
        .unwrap();
        assert_eq!(color_in(job, "int + value", "+", 0), colors[0][6]);
        assert!(
            source_layout_job_for(
                Path::new("sample.c"),
                Some("none"),
                "int",
                FontId::monospace(12.),
                300.,
                &colors
            )
            .is_none()
        );
    }
}

mod bash;
mod c;
mod python;
