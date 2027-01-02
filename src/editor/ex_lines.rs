use super::ex_address::{line_count, line_start, parse_range};
use super::*;

impl Editor {
    pub(super) fn resolve_mark_line(&self, name: char) -> Result<usize, String> {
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
}
