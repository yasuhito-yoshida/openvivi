use super::*;

#[derive(Clone)]
pub(super) struct Hit {
    pub(super) path: Option<PathBuf>,
    pub(super) tab: u64,
    pub(super) line: usize,
    pub(super) col: usize,
    pub(super) excerpt: String,
    pub(super) span: Range<usize>,
}
pub(super) enum Update {
    Found(Hit),
    Skipped(String),
    Visited,
}
pub(super) struct Job {
    pub(super) rx: mpsc::Receiver<Update>,
    pub(super) stop: Arc<AtomicBool>,
    pub(super) files: usize,
    pub(super) skipped: usize,
}

pub(super) fn matches(
    re: &Regex,
    text: &str,
    tab: u64,
    path: Option<PathBuf>,
    tab_width: usize,
    mut emit: impl FnMut(Hit) -> bool,
) {
    let mut start = 0;
    let mut line = 0;
    for m in re.find_iter(text) {
        while let Some(p) = text[start..m.start()].find('\n') {
            line += 1;
            start += p + 1;
        }
        let end = text[m.end()..]
            .find('\n')
            .map_or(text.len(), |p| p + m.end());
        if !emit(Hit {
            tab,
            path: path.clone(),
            line,
            col: super::super::edit::width_with_tab(&text[start..m.start()], tab_width),
            excerpt: text[start..end].to_owned(),
            span: m.range(),
        }) {
            break;
        }
    }
}

impl Search {
    pub(super) fn grep(&mut self, re: Regex) -> Result<(), String> {
        let root = PathBuf::from(&self.folder);
        if !root.is_dir() {
            return Err("フォルダーが見つかりません".into());
        }
        let mask = glob::Pattern::new(&self.pattern).map_err(|e| e.to_string())?;
        let recursive = self.recursive;
        let tab_width = self.tab_width;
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
                        Ok(text) => matches(&re, &text, 0, Some(path), tab_width, |hit| {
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
}
