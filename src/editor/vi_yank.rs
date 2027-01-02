use super::ex_address::{line_count, line_start};
use super::vi_put::trace_put;
use super::*;

impl Editor {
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
