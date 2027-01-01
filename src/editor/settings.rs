use crate::document::Encoding;
use serde_json::{Map, Value};
use std::{fs, io, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Preferences {
    pub line_numbers: bool,
    pub title_modified: bool,
    pub title_version: bool,
    pub title_encoding: bool,
    pub title_line_ending: bool,
    pub title_full_path_duplicates: bool,
    pub new_encoding: Encoding,
    pub new_line_ending: NewLineEnding,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum NewLineEnding {
    #[default]
    Os,
    Lf,
    Crlf,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            line_numbers: true,
            title_modified: false,
            title_version: false,
            title_encoding: false,
            title_line_ending: false,
            title_full_path_duplicates: true,
            new_encoding: Encoding::Utf8,
            new_line_ending: NewLineEnding::Os,
        }
    }
}

pub(super) struct SettingsStore {
    pub path: PathBuf,
    unknown: Value,
}

impl Preferences {
    pub fn apply(&self, editor: &mut super::Editor) {
        editor.preferences = self.clone();
        for tab in &mut editor.tabs {
            tab.show_line_numbers.0 = self.line_numbers;
        }
    }
}

impl SettingsStore {
    pub fn new() -> Self {
        let base = if cfg!(windows) {
            std::env::var_os("APPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        };
        Self {
            path: base
                .unwrap_or_else(std::env::temp_dir)
                .join("OpenViVi/settings.json"),
            unknown: Value::Object(Map::new()),
        }
    }

    pub fn load(&mut self) -> io::Result<Preferences> {
        let text = match fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Preferences::default());
            }
            Err(error) => return Err(error),
        };
        let value: Value = serde_json::from_str(&text)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if value
            .get("schema_version")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            > 1
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "未対応の設定形式です",
            ));
        }
        self.unknown = value.clone();
        let mut prefs = Preferences::default();
        for (field, key) in [
            (&mut prefs.line_numbers, "line_numbers"),
            (&mut prefs.title_modified, "title_modified"),
            (&mut prefs.title_version, "title_version"),
            (&mut prefs.title_encoding, "title_encoding"),
            (&mut prefs.title_line_ending, "title_line_ending"),
            (
                &mut prefs.title_full_path_duplicates,
                "title_full_path_duplicates",
            ),
        ] {
            if let Some(value) = value
                .pointer(&format!("/appearance/{key}"))
                .and_then(Value::as_bool)
            {
                *field = value;
            }
        }
        if let Some(value) = value.pointer("/files/new_encoding").and_then(Value::as_str) {
            prefs.new_encoding = match value {
                "UTF-8 BOM" => Encoding::Utf8Bom,
                "Shift_JIS" => Encoding::ShiftJis,
                _ => Encoding::Utf8,
            };
        }
        if let Some(value) = value
            .pointer("/files/new_line_ending")
            .and_then(Value::as_str)
        {
            prefs.new_line_ending = match value {
                "LF" => NewLineEnding::Lf,
                "CRLF" => NewLineEnding::Crlf,
                _ => NewLineEnding::Os,
            };
        }
        Ok(prefs)
    }

    pub fn save(&mut self, prefs: &Preferences) -> io::Result<()> {
        if !self.unknown.is_object() {
            self.unknown = Value::Object(Map::new());
        }
        let root = self.unknown.as_object_mut().unwrap();
        root.insert("schema_version".into(), 1.into());
        let appearance = root
            .entry("appearance")
            .or_insert_with(|| Value::Object(Map::new()));
        let a = appearance.as_object_mut().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "appearance設定が不正です")
        })?;
        a.insert("line_numbers".into(), prefs.line_numbers.into());
        a.insert("title_modified".into(), prefs.title_modified.into());
        a.insert("title_version".into(), prefs.title_version.into());
        a.insert("title_encoding".into(), prefs.title_encoding.into());
        a.insert("title_line_ending".into(), prefs.title_line_ending.into());
        a.insert(
            "title_full_path_duplicates".into(),
            prefs.title_full_path_duplicates.into(),
        );
        let files = root
            .entry("files")
            .or_insert_with(|| Value::Object(Map::new()));
        let f = files
            .as_object_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "files設定が不正です"))?;
        f.insert("new_encoding".into(), prefs.new_encoding.label().into());
        f.insert(
            "new_line_ending".into(),
            match prefs.new_line_ending {
                NewLineEnding::Os => "OS標準",
                NewLineEnding::Lf => "LF",
                NewLineEnding::Crlf => "CRLF",
            }
            .into(),
        );
        let parent = self
            .path
            .parent()
            .ok_or_else(|| io::Error::other("設定保存先がありません"))?;
        fs::create_dir_all(parent)?;
        let temp = self.path.with_extension("json.tmp");
        fs::write(
            &temp,
            serde_json::to_vec_pretty(&self.unknown).map_err(io::Error::other)?,
        )?;
        fs::rename(temp, &self.path)?;
        Ok(())
    }
}
