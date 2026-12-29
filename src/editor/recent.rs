use std::{
    fs, io,
    path::{Path, PathBuf},
};
#[derive(Default)]
pub struct Recent {
    pub files: Vec<PathBuf>,
    pub pinned: Vec<PathBuf>,
    pub directory: Option<PathBuf>,
    storage: Option<PathBuf>,
}
pub fn identity(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_owned()
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| ".".into())
                .join(path)
        }
    })
}
impl Recent {
    pub fn system() -> io::Result<Self> {
        let base = if cfg!(windows) {
            std::env::var_os("APPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        }
        .ok_or_else(|| io::Error::other("設定ディレクトリが取得できません"))?;
        Self::load(base.join("OpenViVi/recent-files.json"))
    }
    pub fn load(storage: PathBuf) -> io::Result<Self> {
        let mut this = Self {
            storage: Some(storage.clone()),
            ..Default::default()
        };
        let data = match fs::read(&storage) {
            Ok(d) => d,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(this),
            Err(e) => return Err(e),
        };
        let value: serde_json::Value = serde_json::from_slice(&data)?;
        let files = value
            .get("files")
            .and_then(|v| v.as_array())
            .ok_or_else(|| io::Error::other("履歴形式が不正です"))?;
        for path in files {
            let path = path
                .as_str()
                .ok_or_else(|| io::Error::other("履歴のパスが不正です"))?;
            let path = identity(Path::new(path));
            if !this.files.contains(&path) && this.files.len() < 10 {
                this.files.push(path)
            }
        }
        if let Some(pinned) = value.get("pinned") {
            for path in pinned
                .as_array()
                .ok_or_else(|| io::Error::other("ピン留めの形式が不正です"))?
            {
                let path = path
                    .as_str()
                    .ok_or_else(|| io::Error::other("ピン留めのパスが不正です"))?;
                let path = identity(Path::new(path));
                if !this.pinned.contains(&path) {
                    this.pinned.push(path)
                }
            }
        }
        this.directory = value
            .get("directory")
            .and_then(|p| p.as_str())
            .map(PathBuf::from)
            .filter(|p| p.is_dir());
        Ok(this)
    }
    pub fn touch(&mut self, path: &Path) -> io::Result<()> {
        let path = identity(path);
        self.files.retain(|p| identity(p) != path);
        self.directory = path.parent().map(PathBuf::from);
        self.files.insert(0, path);
        self.files.truncate(10);
        self.persist()
    }
    pub fn is_pinned(&self, path: &Path) -> bool {
        let key = identity(path);
        self.pinned.iter().any(|p| identity(p) == key)
    }
    pub fn toggle_pin(&mut self, path: &Path) -> io::Result<()> {
        let key = identity(path);
        if self.is_pinned(&key) {
            self.pinned.retain(|p| identity(p) != key)
        } else {
            self.pinned.push(key)
        }
        self.persist()
    }
    pub fn clear(&mut self) -> io::Result<()> {
        self.files.clear();
        self.persist()
    }
    fn persist(&self) -> io::Result<()> {
        let Some(storage) = &self.storage else {
            return Ok(());
        };
        let parent = storage
            .parent()
            .ok_or_else(|| io::Error::other("履歴保存先が不正です"))?;
        fs::create_dir_all(parent)?;
        let data = serde_json::to_vec_pretty(
            &serde_json::json!({"files":self.files,"pinned":self.pinned,"directory":self.directory}),
        )?;
        let temp = parent.join(format!(".recent-{}.tmp", std::process::id()));
        fs::write(&temp, data)?;
        if let Err(e) = fs::rename(&temp, storage) {
            let _ = fs::remove_file(&temp);
            return Err(e);
        }
        Ok(())
    }
}
impl super::Editor {
    pub(crate) fn load_preferences(&mut self) {
        match Recent::system() {
            Ok(r) => self.recent = r,
            Err(e) => self.tools.log.push(format!("履歴を読み込めません — {e}")),
        }
    }
    pub(super) fn remember_file(&mut self, path: &Path) {
        if let Err(e) = self.recent.touch(path) {
            self.tools.log.push(format!("履歴を保存できません — {e}"))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pins_survive_history_limits_clear_and_restart() {
        let root = std::env::temp_dir().join(format!("openvivi-pins-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let data = root.join("recent.json");
        let file = root.join("日本 語.md");
        fs::write(&file, "text").unwrap();
        // Migration keeps an old record without a pinned field.
        fs::write(
            &data,
            serde_json::to_vec(&serde_json::json!({"files":[file],"directory":root})).unwrap(),
        )
        .unwrap();
        let mut r = Recent::load(data.clone()).unwrap();
        assert_eq!(r.files.len(), 1);
        assert!(r.pinned.is_empty());
        r.toggle_pin(&file).unwrap();
        assert!(r.is_pinned(&root.join("./日本 語.md")));
        for n in 0..11 {
            r.touch(&root.join(format!("{n}.txt"))).unwrap()
        }
        assert_eq!(r.files.len(), 10);
        assert_eq!(r.pinned.len(), 1);
        r.clear().unwrap();
        let mut restored = Recent::load(data.clone()).unwrap();
        assert!(restored.files.is_empty());
        assert_eq!(restored.pinned, vec![file.canonicalize().unwrap()]);
        restored.toggle_pin(&file).unwrap();
        assert!(restored.pinned.is_empty());
        assert!(file.exists());
        assert!(Recent::load(data.clone()).unwrap().pinned.is_empty());
        fs::remove_file(file).unwrap();
        fs::remove_file(data).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn bounded_deduplicated_and_persistent() {
        let root = std::env::temp_dir().join(format!("openvivi-recent-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let data = root.join("recent.json");
        let mut r = Recent::load(data.clone()).unwrap();
        for i in 0..11 {
            r.touch(&root.join(format!("{i}.txt"))).unwrap()
        }
        assert_eq!(r.files.len(), 10);
        assert!(r.files[0].ends_with("10.txt"));
        assert!(r.files[9].ends_with("1.txt"));
        r.touch(&root.join("5.txt")).unwrap();
        assert_eq!(r.files.len(), 10);
        assert!(r.files[0].ends_with("5.txt"));
        let mut loaded = Recent::load(data.clone()).unwrap();
        assert_eq!(loaded.files, r.files);
        loaded.clear().unwrap();
        assert!(Recent::load(data.clone()).unwrap().files.is_empty());
        fs::write(&data, "bad").unwrap();
        assert!(Recent::load(data.clone()).is_err());
        fs::remove_file(data).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
