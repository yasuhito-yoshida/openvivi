use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(crate) struct Document {
    pub text: String,
    saved: String,
    pub crlf: bool,
    saved_crlf: bool,
    path: Option<PathBuf>,
}

impl Document {
    pub fn load(path: &Path) -> io::Result<Self> {
        let raw = fs::read_to_string(path)?;
        let crlf = raw.contains("\r\n") || (!raw.contains("\n") && cfg!(windows));
        let text = raw.replace("\r\n", "\n");
        Ok(Self {
            saved: text.clone(),
            crlf,
            saved_crlf: crlf,
            text,
            path: Some(path.to_owned()),
        })
    }
    pub fn save(&mut self, path: PathBuf) -> io::Result<()> {
        let data = if self.crlf {
            self.text.replace('\n', "\r\n")
        } else {
            self.text.clone()
        };
        fs::write(&path, data)?;
        self.saved_crlf = self.crlf;
        self.path = Some(path);
        self.saved.clone_from(&self.text);
        Ok(())
    }
    #[cfg(test)]
    pub fn set_test_path(&mut self, path: PathBuf) {
        self.path = Some(path);
    }
    pub fn set_crlf(&mut self, value: bool) {
        self.crlf = value;
    }
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    pub fn dirty(&self) -> bool {
        self.text != self.saved || self.crlf != self.saved_crlf
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_save_preserves_state() {
        let mut doc = Document {
            text: "編集中".into(),
            path: Some("original".into()),
            ..Default::default()
        };
        assert!(doc.save(PathBuf::new()).is_err());
        assert_eq!(doc.path(), Some(Path::new("original")));
        assert!(doc.dirty());
        assert_eq!(doc.text, "編集中");
    }
}
