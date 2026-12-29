use regex::{Captures, Regex, RegexBuilder};
use std::ops::Range;

pub fn compile(pattern: &str, magic: bool, case: bool) -> Result<Regex, String> {
    let mut p = pattern
        .replace(r"\<", r"\b{start}")
        .replace(r"\>", r"\b{end}");
    if !magic {
        p = p
            .replace('(', r"\(")
            .replace(')', r"\)")
            .replace(r"\\(", "(")
            .replace(r"\\)", ")");
    }
    RegexBuilder::new(&p)
        .multi_line(true)
        .case_insensitive(!case)
        .build()
        .map_err(|e| e.to_string())
}
pub fn field(s: &str, delimiter: char) -> Result<(String, &str), String> {
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if c == delimiter && !escaped {
            return Ok((
                s[..i].replace(&format!("\\{delimiter}"), &delimiter.to_string()),
                &s[i + c.len_utf8()..],
            ));
        }
        if c == '\\' {
            escaped = !escaped
        } else {
            escaped = false
        }
    }
    Err("区切り文字が閉じられていません".into())
}
pub struct Candidate {
    pub span: Range<usize>,
    pub replacement: String,
    pub row: usize,
}
pub struct Plan {
    pub candidates: Vec<Candidate>,
    pub confirm: bool,
    pub selected_lines: usize,
}
fn address(s: &str, current: usize, last: usize) -> Result<usize, String> {
    match s {
        "." => Ok(current),
        "$" => Ok(last),
        _ => s
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0 && *n <= last + 1)
            .map(|n| n - 1)
            .ok_or_else(|| "行範囲が不正です".into()),
    }
}
pub fn plan(
    text: &str,
    current: usize,
    command: &str,
    magic: bool,
    case: bool,
) -> Result<Plan, String> {
    let lines = text.split('\n').collect::<Vec<_>>();
    let last = lines.len() - 1;
    let mut cmd = command;
    let mut range = current..current + 1;
    if let Some(rest) = cmd.strip_prefix('%') {
        range = 0..lines.len();
        cmd = rest
    } else {
        let n = cmd
            .chars()
            .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '$' | ','))
            .map(char::len_utf8)
            .sum::<usize>();
        if n > 0 {
            let mut parts = cmd[..n].split(',');
            let a = address(parts.next().unwrap(), current, last)?;
            let b = if let Some(p) = parts.next() {
                address(p, current, last)?
            } else {
                a
            };
            if parts.next().is_some() || a > b {
                return Err("行範囲が不正です".into());
            }
            range = a..b + 1;
            cmd = &cmd[n..];
        }
    }
    let mut filter = None;
    if cmd.starts_with("g/") || cmd.starts_with("v/") {
        let invert = cmd.starts_with('v');
        let (pattern, rest) = field(&cmd[2..], '/')?;
        filter = Some((compile(&pattern, magic, case)?, invert));
        if range == (current..current + 1) {
            range = 0..lines.len()
        }
        cmd = rest;
    }
    let cmd = cmd
        .strip_prefix("substitute")
        .or_else(|| cmd.strip_prefix("subst"))
        .or_else(|| cmd.strip_prefix('s'))
        .ok_or("未対応のexコマンドです")?;
    let delimiter = cmd
        .chars()
        .next()
        .filter(|c| !c.is_alphanumeric() && !c.is_whitespace() && *c != '\\')
        .ok_or("置換の区切り文字が不正です")?;
    let (pattern, rest) = field(&cmd[delimiter.len_utf8()..], delimiter)?;
    if pattern.is_empty() {
        return Err("空の検索パターンは未対応です".into());
    }
    let (replacement, flags) = field(rest, delimiter)?;
    if flags.chars().any(|c| !matches!(c, 'g' | 'c' | 'e')) {
        return Err("未対応の置換フラグです".into());
    }
    let re = compile(&pattern, magic, case)?;
    let evaluated = if flags.contains('e') {
        Some(expression(&replacement)?)
    } else {
        None
    };
    let mut candidates = vec![];
    let mut offset = 0;
    let mut selected_lines = 0;
    for (row, line) in lines.iter().enumerate() {
        if range.contains(&row)
            && filter
                .as_ref()
                .is_none_or(|(f, invert)| f.is_match(line) != *invert)
        {
            selected_lines += 1;
            for cap in re.captures_iter(line) {
                let m = cap.get(0).unwrap();
                let value = if let Some(v) = &evaluated {
                    v.clone()
                } else {
                    expand(&replacement, &cap)?
                };
                candidates.push(Candidate {
                    span: offset + m.start()..offset + m.end(),
                    replacement: value,
                    row,
                });
                if !flags.contains('g') {
                    break;
                }
            }
        }
        offset += line.len() + 1;
    }
    Ok(Plan {
        candidates,
        confirm: flags.contains('c'),
        selected_lines: if filter.is_some() { selected_lines } else { 0 },
    })
}
pub fn expand(replacement: &str, caps: &Captures<'_>) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = replacement.chars();
    let mut case = None;
    while let Some(c) = chars.next() {
        let s = if c == '&' {
            caps[0].to_owned()
        } else if c == '\\' {
            match chars.next().ok_or("置換文字列の末尾に逆斜線があります")? {
                'U' => {
                    case = Some(true);
                    continue;
                }
                'L' => {
                    case = Some(false);
                    continue;
                }
                'E' => {
                    case = None;
                    continue;
                }
                c @ '1'..='9' => caps
                    .get(c as usize - '0' as usize)
                    .map_or("", |m| m.as_str())
                    .to_owned(),
                't' => "\t".into(),
                'n' | 'r' => "\n".into(),
                '&' => "&".into(),
                '\\' => "\\".into(),
                _ => return Err("未対応の置換エスケープです".into()),
            }
        } else {
            c.to_string()
        };
        out.push_str(&match case {
            Some(true) => s.to_uppercase(),
            Some(false) => s.to_lowercase(),
            None => s,
        });
    }
    Ok(out)
}
fn expression(s: &str) -> Result<String, String> {
    struct Parser<'a> {
        s: &'a [u8],
        p: usize,
    }
    impl Parser<'_> {
        fn ws(&mut self) {
            while self.s.get(self.p).is_some_and(u8::is_ascii_whitespace) {
                self.p += 1
            }
        }
        fn sum(&mut self) -> Result<f64, String> {
            let mut v = self.product()?;
            loop {
                self.ws();
                let sign = match self.s.get(self.p) {
                    Some(b'+') => 1.,
                    Some(b'-') => -1.,
                    _ => break,
                };
                self.p += 1;
                v += sign * self.product()?
            }
            Ok(v)
        }
        fn product(&mut self) -> Result<f64, String> {
            let mut v = self.atom()?;
            loop {
                self.ws();
                let op = match self.s.get(self.p) {
                    Some(b'*') => b'*',
                    Some(b'/') => b'/',
                    Some(b'%') => b'%',
                    _ => break,
                };
                self.p += 1;
                let n = self.atom()?;
                if n == 0. && op != b'*' {
                    return Err("ゼロ除算です".into());
                }
                v = match op {
                    b'*' => v * n,
                    b'/' => v / n,
                    _ => v % n,
                }
            }
            Ok(v)
        }
        fn atom(&mut self) -> Result<f64, String> {
            self.ws();
            if self.s.get(self.p) == Some(&b'-') {
                self.p += 1;
                return Ok(-self.atom()?);
            }
            if self.s.get(self.p) == Some(&b'+') {
                self.p += 1;
                return self.atom();
            }
            if self.s.get(self.p) == Some(&b'(') {
                self.p += 1;
                let v = self.sum()?;
                self.ws();
                if self.s.get(self.p) != Some(&b')') {
                    return Err("式の括弧が閉じていません".into());
                }
                self.p += 1;
                return Ok(v);
            }
            let start = self.p;
            while self
                .s
                .get(self.p)
                .is_some_and(|b| b.is_ascii_digit() || *b == b'.')
            {
                self.p += 1
            }
            std::str::from_utf8(&self.s[start..self.p])
                .unwrap()
                .parse()
                .map_err(|_| "式置換は数値と四則演算のみ対応しています".into())
        }
    }
    let mut p = Parser {
        s: s.as_bytes(),
        p: 0,
    };
    let n = p.sum()?;
    p.ws();
    if p.p != p.s.len() || !n.is_finite() {
        return Err("未対応または不正な式です".into());
    }
    Ok(n.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn apply(s: &str, cmd: &str) -> String {
        let p = plan(s, 0, cmd, true, true).unwrap();
        let mut s = s.to_owned();
        for c in p.candidates.into_iter().rev() {
            s.replace_range(c.span, &c.replacement)
        }
        s
    }
    #[test]
    fn measured_replacements() {
        let s = "foo foo\nbar foo\nfoo foo";
        assert_eq!(apply(s, "s/foo/AA/"), "AA foo\nbar foo\nfoo foo");
        assert_eq!(apply(s, "%s/foo/X/"), "X foo\nbar X\nX foo");
        assert_eq!(apply(s, "%s/foo/X/g"), "X X\nbar X\nX X");
        assert_eq!(apply(s, "2,3s/foo/3+4/ge"), "foo foo\nbar 7\n7 7");
        assert_eq!(apply(s, "%s/^foo/[&]/g"), "[foo] foo\nbar foo\n[foo] foo");
        assert_eq!(apply(s, "g/^foo/s/foo/Z/g"), "Z Z\nbar foo\nZ Z");
        assert_eq!(apply(s, "v/^foo/s/foo/Z/g"), "foo foo\nbar Z\nfoo foo");
    }
    #[test]
    fn captures_and_invalid() {
        assert_eq!(
            apply("ab12", "s/([a-z]+)([0-9]+)/\\U\\1\\E[\\2]\\&/"),
            "AB[12]&"
        );
        assert!(plan("foo", 0, "s/foo/1\\/0/e", true, true).is_err());
        assert!(plan("foo", 0, "s/[foo/X/", true, true).is_err());
        assert!(compile(r"\<foo\>", true, true).unwrap().is_match("foo!"));
        assert!(
            compile(r"\(foo\)", false, true)
                .unwrap()
                .captures("foo")
                .unwrap()
                .get(1)
                .is_some()
        );
    }
}
