use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Encoding {
    #[default]
    Utf8,
    Utf8Bom,
    ShiftJis,
}

impl Encoding {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::ShiftJis => "Shift_JIS",
        }
    }
}

#[derive(Default)]
pub(crate) struct Document {
    pub text: String,
    saved: String,
    pub crlf: bool,
    saved_crlf: bool,
    pub encoding: Encoding,
    saved_encoding: Encoding,
    pub read_encoding: Option<Encoding>,
    pub mixed_newlines: bool,
    original_bytes: Option<Vec<u8>>,
    path: Option<PathBuf>,
}

impl Document {
    pub(crate) fn new_for_path(path: PathBuf) -> Self {
        Self {
            path: Some(path),
            ..Default::default()
        }
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = fs::read(path)?;
        let encoding = if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            Encoding::Utf8Bom
        } else {
            Encoding::Utf8
        };
        Self::from_bytes(path, bytes, encoding)
    }

    pub(crate) fn load_with_encoding(path: &Path, encoding: Encoding) -> io::Result<Self> {
        Self::from_bytes(path, fs::read(path)?, encoding)
    }

    fn from_bytes(path: &Path, bytes: Vec<u8>, encoding: Encoding) -> io::Result<Self> {
        let payload = if encoding == Encoding::Utf8Bom && bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            &bytes[3..]
        } else {
            bytes.as_slice()
        };
        let decoded =
            match encoding {
                Encoding::Utf8 | Encoding::Utf8Bom => std::str::from_utf8(payload)
                    .map(str::to_owned)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?,
                Encoding::ShiftJis => {
                    let (decoded, _, had_errors) = encoding_rs::SHIFT_JIS.decode(payload);
                    if had_errors {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Shift_JISとして復号できないバイト列です",
                        ));
                    }
                    decoded.into_owned()
                }
            };
        let has_crlf = decoded.contains("\r\n");
        let other_lf = decoded.replace("\r\n", "").contains('\n');
        let mixed_newlines = has_crlf && other_lf;
        let crlf = has_crlf || (!decoded.contains('\n') && cfg!(windows));
        let text = decoded.replace("\r\n", "\n");
        Ok(Self {
            saved: text.clone(),
            crlf,
            saved_crlf: crlf,
            encoding,
            saved_encoding: encoding,
            read_encoding: Some(encoding),
            mixed_newlines,
            original_bytes: Some(bytes),
            text,
            path: Some(path.to_owned()),
        })
    }

    pub(crate) fn reinterpret(&mut self, encoding: Encoding) -> io::Result<()> {
        let bytes = self
            .original_bytes
            .as_deref()
            .ok_or_else(|| io::Error::other("元ファイルのバイト列がありません"))?;
        let payload = if encoding == Encoding::Utf8Bom && bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            &bytes[3..]
        } else {
            bytes
        };
        let decoded =
            match encoding {
                Encoding::Utf8 | Encoding::Utf8Bom => std::str::from_utf8(payload)
                    .map(str::to_owned)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?,
                Encoding::ShiftJis => {
                    let (decoded, _, had_errors) = encoding_rs::SHIFT_JIS.decode(payload);
                    if had_errors {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Shift_JISとして復号できないバイト列です",
                        ));
                    }
                    decoded.into_owned()
                }
            };
        self.text = decoded.replace("\r\n", "\n");
        self.read_encoding = Some(encoding);
        Ok(())
    }

    pub fn set_encoding(&mut self, value: Encoding) {
        self.encoding = value;
    }

    pub fn save(&mut self, path: PathBuf) -> io::Result<()> {
        let text = if self.crlf {
            self.text.replace('\n', "\r\n")
        } else {
            self.text.clone()
        };
        let (mut data, has_errors) = match self.encoding {
            Encoding::Utf8 => (text.into_bytes(), false),
            Encoding::Utf8Bom => {
                let mut bytes = vec![0xef, 0xbb, 0xbf];
                bytes.extend_from_slice(text.as_bytes());
                (bytes, false)
            }
            Encoding::ShiftJis => {
                let (bytes, _, had_errors) = encoding_rs::SHIFT_JIS.encode(&text);
                (bytes.into_owned(), had_errors)
            }
        };
        if has_errors {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Shift_JISで表現できない文字が含まれています",
            ));
        }
        if self.encoding == Encoding::Utf8Bom && !data.starts_with(&[0xef, 0xbb, 0xbf]) {
            data.splice(0..0, [0xef, 0xbb, 0xbf]);
        }
        fs::write(&path, &data)?;
        self.saved_crlf = self.crlf;
        self.saved_encoding = self.encoding;
        self.read_encoding = Some(self.encoding);
        self.mixed_newlines = false;
        self.original_bytes = Some(data);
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

    pub(crate) fn set_new_document_format(&mut self, encoding: Encoding, crlf: bool) {
        self.encoding = encoding;
        self.saved_encoding = encoding;
        self.crlf = crlf;
        self.saved_crlf = crlf;
    }
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    pub fn dirty(&self) -> bool {
        self.text != self.saved
            || self.crlf != self.saved_crlf
            || self.encoding != self.saved_encoding
    }

    pub(crate) fn disk_matches_loaded_version(&self) -> io::Result<bool> {
        let Some(path) = self.path.as_deref() else {
            return Ok(true);
        };
        match self.original_bytes.as_deref() {
            Some(original) => Ok(fs::read(path)? == original),
            None => Ok(!path.exists()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("openvivi-{name}-{id}.txt"));
        fs::write(&path, bytes).unwrap();
        path
    }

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

    #[test]
    fn bom_and_mixed_newlines_round_trip_without_adding_a_bom_to_text() {
        let mut bytes = vec![0xef, 0xbb, 0xbf];
        bytes.extend_from_slice("日本\r\n語\n".as_bytes());
        let path = temp_file("bom-mixed", &bytes);
        let mut doc = Document::load(&path).unwrap();
        assert_eq!(doc.text, "日本\n語\n");
        assert_eq!(doc.read_encoding, Some(Encoding::Utf8Bom));
        assert!(doc.crlf);
        assert!(doc.mixed_newlines);
        doc.save(path.clone()).unwrap();
        let mut expected = vec![0xef, 0xbb, 0xbf];
        expected.extend_from_slice("日本\r\n語\r\n".as_bytes());
        assert_eq!(fs::read(&path).unwrap(), expected);
        assert!(!doc.mixed_newlines);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn shift_jis_load_reinterpret_and_save_track_format_separately() {
        let (bytes, _, had_errors) = encoding_rs::SHIFT_JIS.encode("日本\r\n語");
        assert!(!had_errors);
        let path = temp_file("sjis", &bytes);
        assert!(Document::load(&path).is_err());
        let mut doc = Document::load_with_encoding(&path, Encoding::ShiftJis).unwrap();
        assert_eq!(doc.text, "日本\n語");
        assert_eq!(doc.read_encoding, Some(Encoding::ShiftJis));
        doc.set_encoding(Encoding::Utf8Bom);
        assert!(doc.dirty());
        assert!(doc.reinterpret(Encoding::Utf8).is_err());
        assert_eq!(doc.encoding, Encoding::Utf8Bom);
        assert_eq!(doc.read_encoding, Some(Encoding::ShiftJis));
        assert!(doc.dirty());
        doc.save(path.clone()).unwrap();
        assert_eq!(doc.read_encoding, Some(Encoding::Utf8Bom));
        assert!(!doc.dirty());
        let saved = fs::read(&path).unwrap();
        assert_eq!(&saved[..3], &[0xef, 0xbb, 0xbf]);
        assert_eq!(std::str::from_utf8(&saved[3..]).unwrap(), "日本\r\n語");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn failed_shift_jis_save_keeps_document_and_format_dirty() {
        let mut doc = Document {
            text: "日本🙂".into(),
            ..Default::default()
        };
        doc.set_encoding(Encoding::ShiftJis);
        let path = std::env::temp_dir().join(format!(
            "openvivi-encoding-failure-{}.txt",
            std::process::id()
        ));
        assert!(doc.save(path.clone()).is_err());
        assert_eq!(doc.path(), None);
        assert_eq!(doc.text, "日本🙂");
        assert_eq!(doc.encoding, Encoding::ShiftJis);
        assert!(doc.dirty());
        let _ = fs::remove_file(path);
    }
}
