use super::{Editor, Tab, edit::width};
use eframe::egui::*;
use regex::{Regex, RegexBuilder};
use std::{
    ops::Range,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

#[derive(Clone)]
struct Hit {
    path: Option<PathBuf>,
    tab: u64,
    line: usize,
    col: usize,
    excerpt: String,
    span: Range<usize>,
}
enum Update {
    Found(Hit),
    Skipped(String),
    Visited,
}
struct Job {
    rx: mpsc::Receiver<Update>,
    stop: Arc<AtomicBool>,
    files: usize,
    skipped: usize,
}
#[derive(Default)]
pub struct Search {
    pub query: String,
    replace: String,
    folder: String,
    pattern: String,
    recursive: bool,
    case: bool,
    regex: bool,
    no_wrap: bool,
    hits: Vec<Hit>,
    pub panel: usize,
    index: usize,
    job: Option<Job>,
    confirm: Option<usize>,
    last: Option<(u64, usize)>,
}
fn matches(
    re: &Regex,
    text: &str,
    tab: u64,
    path: Option<PathBuf>,
    mut emit: impl FnMut(Hit) -> bool,
) {
    let mut start = 0;
    let mut line = 0;
    for m in re.find_iter(text) {
        while let Some(p) = text[start..m.start()].find('\n') {
            line += 1;
            start += p + 1
        }
        let end = text[m.end()..]
            .find('\n')
            .map_or(text.len(), |p| p + m.end());
        if !emit(Hit {
            tab,
            path: path.clone(),
            line,
            col: width(&text[start..m.start()]),
            excerpt: text[start..end].to_owned(),
            span: m.range(),
        }) {
            break;
        }
    }
}
impl Search {
    pub fn available(&self, id: usize) -> bool {
        match id {
            21 => self.index > 0,
            22 => self.index + 1 < self.hits.len(),
            _ => !self.hits.is_empty(),
        }
    }
    pub fn vi_case(&self) -> bool {
        self.case
    }
    pub fn vi_wrap(&self) -> bool {
        !self.no_wrap
    }
    pub fn set_vi_query(&mut self, query: String, magic: bool) {
        self.query = super::substitute::compile(&query, magic, self.case)
            .map(|re| re.as_str().to_owned())
            .unwrap_or(query);
        self.regex = true;
    }
    pub fn set_case(&mut self, case: bool) {
        self.case = case
    }
    pub fn set_wrap(&mut self, wrap: bool) {
        self.no_wrap = !wrap
    }
    pub fn ex_grep(
        &mut self,
        query: String,
        folder: String,
        pattern: String,
        magic: bool,
    ) -> Result<(), String> {
        let re = super::substitute::compile(&query, magic, self.case)?;
        self.query = query;
        self.regex = true;
        self.folder = folder;
        self.pattern = pattern;
        self.recursive = true;
        self.grep(re)
    }
    fn compile(&self) -> Result<Regex, String> {
        if self.query.is_empty() {
            return Err("検索語を入力してください".into());
        }
        let s = if self.regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        RegexBuilder::new(&s)
            .case_insensitive(!self.case)
            .multi_line(true)
            .build()
            .map_err(|e| e.to_string())
    }
    pub fn locate(&mut self, t: &mut Tab, ctx: &Context, back: bool) -> Result<(), String> {
        let re = self.compile()?;
        let s = &t.doc.text;
        let r = &t.edit.selection;
        let skip = |m: &regex::Match<'_>| {
            m.is_empty() && self.last == Some((t.id, m.start())) && r.start == m.start()
        };
        let hit = if back {
            re.find_iter(s)
                .filter(|m| m.end() <= r.start && !skip(m))
                .last()
                .or_else(|| {
                    if self.no_wrap {
                        None
                    } else {
                        re.find_iter(s).last()
                    }
                })
        } else {
            re.find_iter(s)
                .find(|m| m.start() >= r.end && !skip(m))
                .or_else(|| if self.no_wrap { None } else { re.find(s) })
        };
        let m = hit.ok_or("該当なし")?;
        self.last = Some((t.id, m.start()));
        t.select(ctx, m.range());
        Ok(())
    }
    fn grep(&mut self, re: Regex) -> Result<(), String> {
        let root = PathBuf::from(&self.folder);
        if !root.is_dir() {
            return Err("フォルダーが見つかりません".into());
        }
        let mask = glob::Pattern::new(&self.pattern).map_err(|e| e.to_string())?;
        let recursive = self.recursive;
        let (tx, rx) = mpsc::sync_channel(256);
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        std::thread::spawn(move || {
            let mut dirs = vec![root];
            while let Some(dir) = dirs.pop() {
                let entries = match std::fs::read_dir(dir) {
                    Ok(e) => e,
                    Err(e) => {
                        let _ = tx.send(Update::Skipped(e.to_string()));
                        continue;
                    }
                };
                for entry in entries.flatten() {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    let path = entry.path();
                    if path.is_symlink() {
                        continue;
                    }
                    if recursive && path.is_dir() {
                        dirs.push(path);
                        continue;
                    }
                    if !path.is_file() || !mask.matches(&entry.file_name().to_string_lossy()) {
                        continue;
                    }
                    if tx.send(Update::Visited).is_err() {
                        return;
                    }
                    match std::fs::read_to_string(&path) {
                        Ok(text) => matches(&re, &text, 0, Some(path), |hit| {
                            !cancel.load(Ordering::Relaxed) && tx.send(Update::Found(hit)).is_ok()
                        }),
                        Err(e) => {
                            let _ = tx.send(Update::Skipped(format!("{}: {e}", path.display())));
                        }
                    }
                }
            }
        });
        self.reset();
        self.job = Some(Job {
            rx,
            stop,
            files: 0,
            skipped: 0,
        });
        Ok(())
    }
    fn reset(&mut self) {
        if let Some(j) = self.job.take() {
            j.stop.store(true, Ordering::Relaxed)
        }
        self.panel = 20;
        self.index = 0;
        self.hits.clear();
    }
}
impl Editor {
    pub(super) fn search_window(&mut self, ctx: &Context, id: usize) {
        let t = &mut self.tabs[self.active];
        let s = &mut self.tools.search;
        let mut done = false;
        Window::new(match id {
            18 => "置換",
            19 => "GREP 検索",
            _ => "検索",
        })
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            if let Some(n) = s.confirm {
                ui.label(format!("{n} 件を置換しますか？"));
                if ui.button("すべて置換する").clicked()
                    && let Ok(re) = s.compile()
                {
                    let text = re
                        .replace_all(&t.doc.text, regex::NoExpand(&s.replace))
                        .into_owned();
                    t.change(ctx, text, 0..0);
                    done = true;
                }
                if ui.button("戻る").clicked() {
                    s.confirm = None
                }
                return;
            }
            ui.label("検索語");
            let field = ui.text_edit_singleline(&mut s.query);
            if self.focus {
                field.request_focus();
                self.focus = false
            }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if id == 18 {
                ui.label("置換文字列");
                ui.text_edit_singleline(&mut s.replace);
            }
            if id == 19 {
                ui.label("フォルダー");
                ui.text_edit_singleline(&mut s.folder);
                ui.label("ファイル名パターン");
                ui.text_edit_singleline(&mut s.pattern);
                ui.checkbox(&mut s.recursive, "サブフォルダーを含む");
            }
            ui.checkbox(&mut s.case, "大文字小文字を区別");
            ui.checkbox(&mut s.regex, "正規表現");
            if id != 19 {
                ui.checkbox(&mut s.no_wrap, "折り返さない");
            }
            match s.compile() {
                Err(e) => {
                    ui.colored_label(Color32::DARK_RED, e);
                }
                Ok(re) => {
                    if id == 19 {
                        if ui.button("検索開始").clicked() || enter {
                            match s.grep(re) {
                                Ok(()) => done = true,
                                Err(e) => self.error = e,
                            }
                        }
                    } else {
                        ui.horizontal(|ui| {
                            if ui.button("次を検索").clicked() || enter {
                                match s.locate(t, ctx, false) {
                                    Ok(()) => {
                                        self.error.clear();
                                        done = id != 18
                                    }
                                    Err(e) => self.error = e,
                                }
                            }
                            if ui.button("すべて検索").clicked() {
                                s.reset();
                                matches(&re, &t.doc.text, t.id, None, |h| {
                                    s.hits.push(h);
                                    true
                                });
                                done = true
                            }
                        });
                        if id == 18 {
                            ui.horizontal(|ui| {
                                if ui.button("置換").clicked() {
                                    let r = t.edit.selection.clone();
                                    if re
                                        .find_at(&t.doc.text, r.start)
                                        .is_some_and(|m| m.range() == r)
                                    {
                                        let mut text = t.doc.text.clone();
                                        text.replace_range(r.clone(), &s.replace);
                                        let end = r.start + s.replace.len();
                                        t.change(ctx, text, end..end);
                                        done = true;
                                    } else {
                                        self.error =
                                            "「次を検索」で置換箇所を選択してください".into()
                                    }
                                }
                                if ui.button("すべて置換…").clicked() {
                                    let n = re.find_iter(&t.doc.text).count();
                                    if n == 0 {
                                        self.error = "該当なし".into()
                                    } else {
                                        s.confirm = Some(n)
                                    }
                                }
                            });
                        }
                    }
                }
            }
            ui.colored_label(Color32::DARK_RED, &self.error);
            if ui.button("閉じる").clicked() {
                done = true
            }
        });
        if done {
            self.tools.window = None
        }
    }
    pub(super) fn start_search(&mut self, id: usize) {
        let t = &self.tabs[self.active];
        let s = &mut self.tools.search;
        if !t.edit.selection.is_empty() {
            s.query = t.doc.text[t.edit.selection.clone()].to_owned()
        }
        if s.folder.is_empty() {
            s.folder = ".".into();
            s.pattern = "*".into()
        }
        s.confirm = None;
        self.focus = true;
        self.tools.window = Some(id)
    }
    pub(super) fn results(&mut self, id: usize, ctx: &Context) {
        let s = &mut self.tools.search;
        if id == 20 || id == 34 {
            s.panel = if s.panel == id { 0 } else { id };
            return;
        }
        s.panel = 20;
        if id == 21 {
            s.index = s.index.saturating_sub(1);
            return;
        }
        if id == 22 {
            s.index += 1;
            return;
        }
        let Some(h) = s.hits.get(s.index).cloned() else {
            return;
        };
        if let Some(path) = h.path {
            self.open(path);
            if !self.error.is_empty() {
                return;
            }
        } else if let Some(i) = self.tabs.iter().position(|t| t.id == h.tab) {
            self.switch(i)
        } else {
            self.error = "文書が閉じられています".into();
            return;
        }
        let t = &mut self.tabs[self.active];
        let valid = t.doc.text.get(..h.span.start).is_some_and(|p| {
            p.bytes().filter(|&b| b == 10).count() == h.line
                && width(p.rsplit('\n').next().unwrap()) == h.col
        }) && t.doc.text.get(h.span.clone()).is_some()
            && t.doc
                .text
                .split('\n')
                .nth(h.line)
                .is_some_and(|line| h.excerpt.split('\n').next() == Some(line));
        if valid {
            t.select(ctx, h.span)
        } else {
            self.error = "内容が変わりました。再検索してください".into()
        }
    }
    pub(super) fn panel(&mut self, ctx: &Context) {
        let s = &mut self.tools.search;
        let mut finished = false;
        if let Some(job) = &mut s.job {
            for _ in 0..512 {
                match job.rx.try_recv() {
                    Ok(Update::Found(h)) => s.hits.push(h),
                    Ok(Update::Visited) => job.files += 1,
                    Ok(Update::Skipped(msg)) => {
                        job.skipped += 1;
                        self.tools.log.push(msg)
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(_) => {
                        finished = true;
                        break;
                    }
                }
            }
            if finished {
                self.error = format!(
                    "GREP {} ファイル・{} 件・読込不可 {} 件",
                    job.files,
                    s.hits.len(),
                    job.skipped
                );
                s.job = None;
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
        if s.panel == 0 {
            return;
        }
        let mut jump = false;
        TopBottomPanel::bottom("results")
            .resizable(true)
            .default_height(155.)
            .show(ctx, |ui| {
                if self.dialog.is_some() || self.tools.window.is_some() {
                    ui.disable()
                }
                ui.horizontal(|ui| {
                    if ui.button("×").clicked() {
                        s.panel = 0
                    }
                    if s.panel == 34 {
                        ui.label("メッセージ");
                    } else {
                        ui.label(format!("検索結果  {} 件", s.hits.len()));
                    }
                    if let Some(job) = &s.job {
                        ui.label(format!("{} ファイル", job.files));
                        if ui.button("中止").clicked() {
                            job.stop.store(true, Ordering::Relaxed);
                        }
                    }
                });
                ScrollArea::both().show(ui, |ui| {
                    if s.panel == 34 {
                        for msg in self.tools.log.iter().rev() {
                            ui.label(msg);
                        }
                        return;
                    }
                    for (i, h) in s.hits.iter().enumerate() {
                        let file = h
                            .path
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .or_else(|| {
                                self.tabs
                                    .iter()
                                    .find(|t| t.id == h.tab)
                                    .map(Tab::description)
                            })
                            .unwrap_or_default();
                        let r = ui.selectable_label(
                            s.index == i,
                            format!("{}  {}:{}   {}", file, h.line + 1, h.col + 1, h.excerpt),
                        );
                        if r.clicked() {
                            s.index = i
                        }
                        if r.double_clicked()
                            || r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            s.index = i;
                            jump = true
                        }
                    }
                });
            });
        if jump {
            self.results(23, ctx)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn find_wrap_and_zero_width() {
        let mut t = Tab::default();
        let ctx = Context::default();
        t.doc.text = "abc日本ABC".into();
        let mut s = Search {
            query: "abc".into(),
            ..Default::default()
        };
        s.locate(&mut t, &ctx, false).unwrap();
        assert_eq!(t.edit.selection, 0..3);
        s.locate(&mut t, &ctx, false).unwrap();
        assert_eq!(t.edit.selection, 9..12);
        s.no_wrap = true;
        assert!(s.locate(&mut t, &ctx, false).is_err());
        assert_eq!(t.edit.selection, 9..12);
        s.no_wrap = false;
        s.regex = true;
        s.query = r"\b".into();
        t.select(&ctx, 0..0);
        s.locate(&mut t, &ctx, false).unwrap();
        s.locate(&mut t, &ctx, false).unwrap();
        assert_eq!(t.edit.selection, 12..12);
        s.query = "[".into();
        assert!(s.compile().is_err());
    }
    #[test]
    fn grep_filters_and_reopens_file() {
        let root = std::env::temp_dir().join(format!("openvivi-grep-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let p = root.join("sample.txt");
        std::fs::write(&p, "日本語\nあいうabc").unwrap();
        let mut e = Editor::default();
        e.tabs[0].doc.text = "保持".into();
        let s = &mut e.tools.search;
        s.query = "abc".into();
        s.folder = root.display().to_string();
        s.pattern = "*.txt".into();
        s.grep(s.compile().unwrap()).unwrap();
        let job = s.job.take().unwrap();
        for update in job.rx {
            if let Update::Found(h) = update {
                s.hits.push(h)
            }
        }
        assert_eq!(s.hits.len(), 1);
        assert_eq!(s.hits[0].col, 6);
        let ctx = Context::default();
        e.results(23, &ctx);
        assert_eq!(e.tabs.len(), 2);
        assert_eq!(e.tabs[0].doc.text, "保持");
        assert_eq!(e.tabs[1].edit.selection, 19..22);
        e.tabs[1].doc.text = "短".into();
        e.results(23, &ctx);
        assert!(e.error.contains("再検索"));
        std::fs::remove_file(p).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
