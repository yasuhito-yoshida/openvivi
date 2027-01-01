use super::{Editor, Mode, input::bounds, substitute, vi::Confirmation};
use eframe::egui::*;
use std::path::PathBuf;
impl Editor {
    fn vi_close(&mut self, ctx: &Context) {
        if self.tabs.len() > 1 {
            self.remove_active();
            self.tabs[self.active].mode = Mode::Normal
        } else {
            self.closing = true;
            ctx.send_viewport_cmd(ViewportCommand::Close)
        }
    }
    fn ex_save(&mut self, arg: &str, force: bool) -> Result<(), String> {
        let t = &self.tabs[self.active];
        let path = if arg.trim().is_empty() {
            t.doc
                .path()
                .map(PathBuf::from)
                .ok_or("ファイル名がありません")?
        } else {
            PathBuf::from(unquote(arg))
        };
        if t.edit.readonly
            && t.doc
                .path()
                .is_some_and(|p| p == path || p.canonicalize().ok() == path.canonicalize().ok())
        {
            return Err("読み取り専用です".into());
        }
        if self.find_path(&path).is_some_and(|i| i != self.active) {
            return Err("別のタブで開いているファイルです".into());
        }
        let same = t.doc.path().is_some_and(|p| {
            p == path
                || p.canonicalize()
                    .is_ok_and(|p| path.canonicalize().is_ok_and(|q| p == q))
        });
        if path.exists() && !same && !force {
            return Err("保存先が存在します。上書きする場合は :w! パス を使用してください".into());
        }
        self.write(path);
        if self.error.is_empty() {
            Ok(())
        } else {
            Err(self.error.clone())
        }
    }
    fn ex_set_option(&mut self, setting: &str) -> Result<(), String> {
        let setting = setting.trim();
        if setting.is_empty() || setting.chars().any(char::is_whitespace) {
            return Err("設定は1つずつ指定してください".into());
        }
        let tab = &mut self.tabs[self.active];
        match setting {
            "number" | "nu" => tab.show_line_numbers.0 = true,
            "nonumber" | "nonu" => tab.show_line_numbers.0 = false,
            "number!" | "nu!" | "invnumber" | "invnu" => {
                tab.show_line_numbers.0 = !tab.show_line_numbers.0
            }
            "number?" | "nu?" => {
                self.error = if tab.show_line_numbers.0 {
                    "number"
                } else {
                    "nonumber"
                }
                .into();
            }
            "magic" => self.vi.magic = true,
            "nomagic" => self.vi.magic = false,
            "ignorecase" => self.tools.search.set_case(false),
            "noignorecase" => self.tools.search.set_case(true),
            "wrapscan" => self.tools.search.set_wrap(true),
            "nowrapscan" => self.tools.search.set_wrap(false),
            "ff=unix" => tab.doc.set_crlf(false),
            "ff=dos" => tab.doc.set_crlf(true),
            _ => return Err("未対応の設定です".into()),
        }
        Ok(())
    }

    pub(super) fn ex(&mut self, ctx: &Context, command: &str) -> Result<(), String> {
        self.error.clear();
        let cmd = command.trim();
        if cmd.is_empty() {
            return Ok(());
        }
        let (name, arg) = cmd.split_once(char::is_whitespace).unwrap_or((cmd, ""));
        if matches!(name, "set" | "se") {
            self.ex_set_option(arg)?;
            return Ok(());
        }
        if self.ex_yank_put(ctx, cmd)? {
            return Ok(());
        }
        match name {
            "md" | "mdclose" => {
                if !arg.is_empty() {
                    return Err("引数は指定できません".into());
                }
                self.set_markdown(name == "md")
            }
            "w" | "write" | "w!" => self.ex_save(arg, name.ends_with('!')),
            "wq" | "wq!" | "x" | "xit" => {
                if name != "x" && name != "xit" || self.tabs[self.active].doc.dirty() {
                    self.ex_save(arg, name.ends_with('!'))?
                }
                self.vi_close(ctx);
                Ok(())
            }
            "q" | "quit" | "q!" => {
                if !arg.is_empty() {
                    return Err("引数は指定できません".into());
                }
                if name != "q!" && self.tabs[self.active].doc.dirty() {
                    return Err("未保存の変更があります。:w または :q!".into());
                }
                self.vi_close(ctx);
                Ok(())
            }
            "qa" | "qall" | "qa!" | "qall!" => {
                if !arg.is_empty() {
                    return Err("引数は指定できません".into());
                }
                if !name.ends_with('!') && self.tabs.iter().any(|t| t.doc.dirty()) {
                    return Err("未保存のタブがあります".into());
                }
                self.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
                Ok(())
            }
            "wa" | "wall" => {
                if !arg.is_empty() {
                    return Err("引数は指定できません".into());
                }
                if self.tabs.iter().any(|t| {
                    t.edit.readonly && t.doc.dirty() || t.doc.dirty() && t.doc.path().is_none()
                }) {
                    return Err("未命名または読み取り専用のタブがあります".into());
                }
                self.save_all();
                if self.error.is_empty() {
                    Ok(())
                } else {
                    Err(self.error.clone())
                }
            }
            "e" | "edit" => {
                if arg.is_empty() {
                    return Err("ファイル名がありません".into());
                }
                self.open(PathBuf::from(unquote(arg)));
                self.tabs[self.active].mode = Mode::Normal;
                if self.error.is_empty() {
                    Ok(())
                } else {
                    Err(self.error.clone())
                }
            }
            "grep" => {
                let args = arguments(arg)?;
                if args.len() != 3 {
                    return Err(":grep 正規表現 フォルダー パターン".into());
                }
                self.tools.search.ex_grep(
                    args[0].clone(),
                    args[1].clone(),
                    args[2].clone(),
                    self.vi.magic,
                )
            }
            _ => {
                if cmd == "$" || cmd.chars().all(|c| c.is_ascii_digit()) {
                    let t = &mut self.tabs[self.active];
                    let count = t.doc.text.split('\n').count();
                    let row = if cmd == "$" {
                        count
                    } else {
                        cmd.parse::<usize>().map_err(|_| "行番号が不正です")?
                    };
                    if row == 0 || row > count {
                        return Err("行番号が範囲外です".into());
                    }
                    let p = t
                        .doc
                        .text
                        .split_inclusive('\n')
                        .take(row - 1)
                        .map(str::len)
                        .sum();
                    t.select(ctx, p..p);
                    return Ok(());
                }
                if self.tabs[self.active].locked() {
                    return Err("本文は変更できません".into());
                }
                let t = &mut self.tabs[self.active];
                let row = t.doc.text[..t.edit.selection.start]
                    .bytes()
                    .filter(|b| *b == 10)
                    .count();
                let plan = substitute::plan(
                    &t.doc.text,
                    row,
                    cmd,
                    self.vi.magic,
                    self.tools.search.vi_case(),
                )?;
                if plan.candidates.is_empty() {
                    self.error = "該当なし".into();
                    return Ok(());
                }
                if plan.confirm {
                    let span = plan.candidates[0].span.clone();
                    self.vi.confirm = Some(Confirmation {
                        plan,
                        index: 0,
                        shift: 0,
                        old: t.snapshot(),
                        undo: t.edit.undo.len(),
                        count: 0,
                    });
                    t.select(ctx, span);
                } else {
                    let count = plan.candidates.len();
                    let last = plan.candidates.last().unwrap().span.start;
                    let shift: isize = plan
                        .candidates
                        .iter()
                        .take(count - 1)
                        .map(|c| c.replacement.len() as isize - c.span.len() as isize)
                        .sum();
                    let mut text = t.doc.text.clone();
                    for c in plan.candidates.iter().rev() {
                        text.replace_range(c.span.clone(), &c.replacement)
                    }
                    let at = (last as isize + shift) as usize;
                    let start = bounds(&text, at.min(text.len())).0;
                    t.change(ctx, text, start..start);
                    self.error = format!(
                        "{count} 件置換{}",
                        if plan.selected_lines > 0 {
                            format!(" / {} 行選別", plan.selected_lines)
                        } else {
                            String::new()
                        }
                    );
                }
                Ok(())
            }
        }
    }
}
fn unquote(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(s)
}
fn arguments(s: &str) -> Result<Vec<String>, String> {
    let mut args = vec![];
    let mut word = String::new();
    let mut quote = false;
    for c in s.chars() {
        if c == '"' {
            quote = !quote
        } else if c.is_whitespace() && !quote {
            if !word.is_empty() {
                args.push(std::mem::take(&mut word))
            }
        } else {
            word.push(c)
        }
    }
    if quote {
        return Err("引用符が閉じていません".into());
    }
    if !word.is_empty() {
        args.push(word)
    }
    Ok(args)
}
