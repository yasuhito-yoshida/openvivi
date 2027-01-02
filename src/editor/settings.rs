use crate::document::Encoding;
use eframe::egui::Color32;
use serde_json::{Map, Value};
use std::{fmt::Display, fs, io, path::PathBuf, str::FromStr};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Preferences {
    pub start_normal: bool,
    pub ui_size: u8,
    pub editor_size: u8,
    pub line_numbers: bool,
    pub ruler: bool,
    pub eof_marker: bool,
    pub current_line: bool,
    pub title_modified: bool,
    pub title_version: bool,
    pub title_encoding: bool,
    pub title_line_ending: bool,
    pub title_full_path_duplicates: bool,
    pub tab_width: u8,
    pub indent_width: u8,
    pub alignment_width: u16,
    pub case_sensitive: bool,
    pub search_wrap: bool,
    pub gui_regex: bool,
    pub vi_magic: bool,
    pub new_encoding: Encoding,
    pub new_line_ending: NewLineEnding,
    pub markdown_open_on_file_open: bool,
    pub syntax_colors: [[Color32; 7]; 3],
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
            start_normal: true,
            ui_size: 16,
            editor_size: 30,
            line_numbers: true,
            ruler: true,
            eof_marker: true,
            current_line: true,
            title_modified: false,
            title_version: false,
            title_encoding: false,
            title_line_ending: false,
            title_full_path_duplicates: true,
            tab_width: 4,
            indent_width: 4,
            alignment_width: 80,
            case_sensitive: false,
            search_wrap: true,
            gui_regex: false,
            vi_magic: true,
            new_encoding: Encoding::Utf8,
            new_line_ending: NewLineEnding::Os,
            markdown_open_on_file_open: false,
            syntax_colors: super::syntax::default_colors(),
        }
    }
}

pub(super) struct SettingsStore {
    pub path: PathBuf,
    unknown: Value,
    baseline: Baseline,
    protected: Option<String>,
    warnings: Vec<String>,
    failpoint: Option<SaveFailpoint>,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) enum IntegerField {
    UiSize,
    EditorSize,
    TabWidth,
    IndentWidth,
    AlignmentWidth,
}

impl IntegerField {
    const ALL: [Self; 5] = [
        Self::UiSize,
        Self::EditorSize,
        Self::TabWidth,
        Self::IndentWidth,
        Self::AlignmentWidth,
    ];

    pub fn category(self) -> usize {
        match self {
            Self::UiSize | Self::EditorSize => 1,
            Self::TabWidth | Self::IndentWidth | Self::AlignmentWidth => 2,
        }
    }

    fn index(self) -> usize {
        match self {
            Self::UiSize => 0,
            Self::EditorSize => 1,
            Self::TabWidth => 2,
            Self::IndentWidth => 3,
            Self::AlignmentWidth => 4,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct IntegerDraft {
    text: [String; 5],
    errors: [Option<String>; 5],
    focus: Option<IntegerField>,
}

impl IntegerDraft {
    pub fn from_preferences(preferences: &Preferences) -> Self {
        Self {
            text: [
                preferences.ui_size.to_string(),
                preferences.editor_size.to_string(),
                preferences.tab_width.to_string(),
                preferences.indent_width.to_string(),
                preferences.alignment_width.to_string(),
            ],
            errors: std::array::from_fn(|_| None),
            focus: None,
        }
    }

    pub fn text(&self, field: IntegerField) -> &str {
        &self.text[field.index()]
    }

    pub fn text_mut(&mut self, field: IntegerField) -> &mut String {
        &mut self.text[field.index()]
    }

    pub fn error(&self, field: IntegerField) -> Option<&str> {
        self.errors[field.index()].as_deref()
    }

    pub fn take_focus(&mut self, field: IntegerField) -> bool {
        if self.focus == Some(field) {
            self.focus = None;
            true
        } else {
            false
        }
    }

    pub fn validate_field(&mut self, field: IntegerField, preferences: &mut Preferences) -> bool {
        let raw = self.text(field);
        let error = match field {
            IntegerField::UiSize => assign_integer(raw, 16_u8, 32_u8, &mut preferences.ui_size),
            IntegerField::EditorSize => {
                assign_integer(raw, 12_u8, 72_u8, &mut preferences.editor_size)
            }
            IntegerField::TabWidth => assign_integer(raw, 1_u8, 16_u8, &mut preferences.tab_width),
            IntegerField::IndentWidth => {
                assign_integer(raw, 1_u8, 16_u8, &mut preferences.indent_width)
            }
            IntegerField::AlignmentWidth => {
                assign_integer(raw, 20_u16, 1000_u16, &mut preferences.alignment_width)
            }
        };
        let index = field.index();
        self.errors[index] = error;
        self.errors[index].is_none()
    }

    pub fn validate_all(&mut self, preferences: &mut Preferences) -> Option<IntegerField> {
        let mut first_invalid = None;
        for field in IntegerField::ALL {
            if !self.validate_field(field, preferences) && first_invalid.is_none() {
                first_invalid = Some(field);
            }
        }
        self.focus = first_invalid;
        first_invalid
    }

    pub fn sync_valid_field(&mut self, field: IntegerField, preferences: &mut Preferences) {
        self.validate_field(field, preferences);
    }

    pub fn step_field(&mut self, field: IntegerField, delta: i8, preferences: &mut Preferences) {
        if !self.validate_field(field, preferences) {
            return;
        }
        match field {
            IntegerField::UiSize => {
                let value = step_u8(preferences.ui_size, 16, 32, delta);
                preferences.ui_size = value;
                self.text[field.index()] = value.to_string();
            }
            IntegerField::EditorSize => {
                let value = step_u8(preferences.editor_size, 12, 72, delta);
                preferences.editor_size = value;
                self.text[field.index()] = value.to_string();
            }
            IntegerField::TabWidth => {
                let value = step_u8(preferences.tab_width, 1, 16, delta);
                preferences.tab_width = value;
                self.text[field.index()] = value.to_string();
            }
            IntegerField::IndentWidth => {
                let value = step_u8(preferences.indent_width, 1, 16, delta);
                preferences.indent_width = value;
                self.text[field.index()] = value.to_string();
            }
            IntegerField::AlignmentWidth => {
                let value = step_u16(preferences.alignment_width, 20, 1000, delta);
                preferences.alignment_width = value;
                self.text[field.index()] = value.to_string();
            }
        }
        self.errors[field.index()] = None;
    }

    pub fn normalize_from_preferences(&mut self, preferences: &Preferences) {
        self.text = [
            preferences.ui_size.to_string(),
            preferences.editor_size.to_string(),
            preferences.tab_width.to_string(),
            preferences.indent_width.to_string(),
            preferences.alignment_width.to_string(),
        ];
        self.errors = std::array::from_fn(|_| None);
        self.focus = None;
    }

    pub fn reset(&mut self, preferences: &Preferences) {
        *self = Self::from_preferences(preferences);
    }
}

fn step_u8(value: u8, min: u8, max: u8, delta: i8) -> u8 {
    if delta >= 0 {
        value.saturating_add(delta as u8).min(max)
    } else {
        value.saturating_sub(delta.unsigned_abs()).max(min)
    }
}

fn step_u16(value: u16, min: u16, max: u16, delta: i8) -> u16 {
    if delta >= 0 {
        value.saturating_add(delta as u16).min(max)
    } else {
        value
            .saturating_sub(u16::from(delta.unsigned_abs()))
            .max(min)
    }
}

fn assign_integer<T>(raw: &str, min: T, max: T, target: &mut T) -> Option<String>
where
    T: Copy + Display + FromStr + PartialOrd,
{
    match parse_integer(raw, min, max) {
        Ok(value) => {
            *target = value;
            None
        }
        Err(message) => Some(message),
    }
}

fn parse_integer<T>(raw: &str, min: T, max: T) -> Result<T, String>
where
    T: Copy + Display + FromStr + PartialOrd,
{
    let value = raw
        .parse::<T>()
        .map_err(|_| format!("整数を入力してください（許可範囲: {min}～{max}）"))?;
    if !(min..=max).contains(&value) {
        return Err(format!("許可範囲は{min}～{max}です"));
    }
    Ok(value)
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SaveFailpoint {
    TempWrite,
    Backup,
    Replace,
    ReplaceAndRestore,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Baseline {
    Missing,
    Bytes(Vec<u8>),
    Unreadable,
}

pub(super) fn valid_syntax_colors(colors: &[[Color32; 7]; 3]) -> bool {
    colors.iter().flatten().all(|color| {
        let [r, g, b, a] = color.to_array();
        let alpha = f64::from(a) / 255.0;
        let channels = [r, g, b].map(|value| {
            let srgb = (f64::from(value) * alpha + 255.0 * (1.0 - alpha)) / 255.0;
            if srgb <= 0.04045 {
                srgb / 12.92
            } else {
                ((srgb + 0.055) / 1.055).powf(2.4)
            }
        });
        let luminance = 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
        1.05 / (luminance + 0.05) >= 3.0
    })
}

impl Preferences {
    fn validate(&self) -> io::Result<()> {
        if !(16..=32).contains(&self.ui_size)
            || !(12..=72).contains(&self.editor_size)
            || !(1..=16).contains(&self.tab_width)
            || !(1..=16).contains(&self.indent_width)
            || !(20..=1000).contains(&self.alignment_width)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "設定値が許可範囲外です",
            ));
        }
        if !valid_syntax_colors(&self.syntax_colors) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "カラー設定のコントラストが不足しています",
            ));
        }
        Ok(())
    }

    pub fn apply(&self, editor: &mut super::Editor) {
        editor.preferences = self.clone();
        for tab in &mut editor.tabs {
            tab.show_line_numbers.0 = self.line_numbers;
            tab.display_tab_width = usize::from(self.tab_width);
        }
    }
}

impl super::Editor {
    pub(super) fn save_and_apply_preferences(&mut self, draft: &Preferences) -> io::Result<()> {
        self.settings_store.save(draft)?;
        draft.apply(self);
        Ok(())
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
        Self::at(
            base.unwrap_or_else(std::env::temp_dir)
                .join("OpenViVi/settings.json"),
        )
    }

    fn at(path: PathBuf) -> Self {
        Self {
            path,
            unknown: Value::Object(Map::new()),
            baseline: Baseline::Missing,
            protected: None,
            warnings: Vec::new(),
            failpoint: None,
        }
    }

    pub fn is_protected(&self) -> bool {
        self.protected.is_some()
    }

    pub fn protection_message(&self) -> Option<&str> {
        self.protected.as_deref()
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    fn protect<T>(&mut self, message: impl Into<String>) -> io::Result<T> {
        let message = message.into();
        self.protected = Some(message.clone());
        Err(io::Error::new(io::ErrorKind::InvalidData, message))
    }

    pub fn load(&mut self) -> io::Result<Preferences> {
        self.warnings.clear();
        self.protected = None;
        self.unknown = Value::Object(Map::new());
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.baseline = Baseline::Missing;
                self.unknown = Value::Object(Map::new());
                return Ok(Preferences::default());
            }
            Err(error) => {
                self.baseline = Baseline::Unreadable;
                return self.protect(format!("設定ファイルを読み込めません — {error}"));
            }
        };
        self.baseline = Baseline::Bytes(bytes.clone());
        let text = match std::str::from_utf8(&bytes) {
            Ok(text) => text,
            Err(error) => {
                return self.protect(format!("設定ファイルがUTF-8ではありません — {error}"));
            }
        };
        let value: Value = match serde_json::from_str(text) {
            Ok(value) => value,
            Err(error) => return self.protect(format!("設定JSONが不正です — {error}")),
        };
        if !value.is_object() {
            return self.protect("設定JSONのトップレベルはオブジェクトである必要があります");
        }
        for section in [
            "general",
            "appearance",
            "editing",
            "search",
            "vi",
            "files",
            "markdown",
            "syntax",
        ] {
            if value
                .get(section)
                .is_some_and(|section| !section.is_object())
            {
                self.warnings.push(format!(
                    "{section}設定がオブジェクトではありません。既定値を使います"
                ));
            }
        }
        let version = match value.get("schema_version") {
            None => 0,
            Some(version) => match version.as_i64().filter(|version| *version >= 0) {
                Some(version) => version,
                None => return self.protect("schema_versionは0以上の整数である必要があります"),
            },
        };
        if version > 1 {
            return self.protect(format!("未対応の設定形式です（schema_version {version}）"));
        }
        self.unknown = value.clone();
        let mut prefs = Preferences::default();
        if let Some(mode) = value.pointer("/general/start_mode") {
            match mode.as_str() {
                Some("INSERT") => prefs.start_normal = false,
                Some("NORMAL") => prefs.start_normal = true,
                _ => self
                    .warnings
                    .push("general.start_modeの値が不正です。既定値を使います".into()),
            }
        }
        for (field, path, minimum, maximum) in [
            (&mut prefs.ui_size, "/appearance/ui_size", 16_u64, 32_u64),
            (
                &mut prefs.editor_size,
                "/appearance/editor_size",
                12_u64,
                72_u64,
            ),
            (&mut prefs.tab_width, "/editing/tab_width", 1_u64, 16_u64),
            (
                &mut prefs.indent_width,
                "/editing/indent_width",
                1_u64,
                16_u64,
            ),
        ] {
            if let Some(value) = value.pointer(path) {
                if let Some(value) = value
                    .as_u64()
                    .filter(|value| (minimum..=maximum).contains(value))
                {
                    *field = value as u8;
                } else {
                    self.warnings.push(format!(
                        "{}の値が範囲外です。既定値を使います",
                        path.trim_start_matches('/').replace('/', ".")
                    ));
                }
            }
        }
        if let Some(value) = value.pointer("/editing/alignment_width") {
            if let Some(value) = value.as_u64().filter(|value| (20..=1000).contains(value)) {
                prefs.alignment_width = value as u16;
            } else {
                self.warnings
                    .push("editing.alignment_widthの値が範囲外です。既定値を使います".into());
            }
        }
        for (field, key) in [
            (&mut prefs.line_numbers, "line_numbers"),
            (&mut prefs.ruler, "ruler"),
            (&mut prefs.eof_marker, "eof_marker"),
            (&mut prefs.current_line, "current_line"),
            (&mut prefs.title_modified, "title_modified"),
            (&mut prefs.title_version, "title_version"),
            (&mut prefs.title_encoding, "title_encoding"),
            (&mut prefs.title_line_ending, "title_line_ending"),
            (
                &mut prefs.title_full_path_duplicates,
                "title_full_path_duplicates",
            ),
        ] {
            if let Some(value) = value.pointer(&format!("/appearance/{key}")) {
                if let Some(parsed) = value.as_bool() {
                    *field = parsed;
                } else {
                    self.warnings
                        .push(format!("appearance.{key}の値が不正です。既定値を使います"));
                }
            }
        }
        for (field, path) in [
            (&mut prefs.case_sensitive, "/search/case_sensitive"),
            (&mut prefs.search_wrap, "/search/wrap"),
            (&mut prefs.gui_regex, "/search/gui_regex"),
            (&mut prefs.vi_magic, "/vi/magic"),
            (
                &mut prefs.markdown_open_on_file_open,
                "/markdown/open_on_file_open",
            ),
        ] {
            if let Some(value) = value.pointer(path) {
                if let Some(value) = value.as_bool() {
                    *field = value;
                } else {
                    self.warnings.push(format!(
                        "{}の値が不正です。既定値を使います",
                        path.trim_start_matches('/').replace('/', ".")
                    ));
                }
            }
        }
        if let Some(value) = value.pointer("/files/new_encoding") {
            prefs.new_encoding = match value.as_str() {
                Some("UTF-8") => Encoding::Utf8,
                Some("UTF-8 BOM") => Encoding::Utf8Bom,
                Some("Shift_JIS") => Encoding::ShiftJis,
                _ => {
                    self.warnings
                        .push("files.new_encodingの値が不正です。既定値を使います".into());
                    prefs.new_encoding
                }
            };
        }
        if let Some(value) = value.pointer("/files/new_line_ending") {
            prefs.new_line_ending = match value.as_str() {
                Some("OS標準") => NewLineEnding::Os,
                Some("LF") => NewLineEnding::Lf,
                Some("CRLF") => NewLineEnding::Crlf,
                _ => {
                    self.warnings
                        .push("files.new_line_endingの値が不正です。既定値を使います".into());
                    prefs.new_line_ending
                }
            };
        }
        for (language_index, language) in ["c", "python", "bash"].iter().enumerate() {
            for (category_index, category) in [
                "keyword",
                "line_comment",
                "block_comment",
                "string",
                "character",
                "preprocessor",
                "operator",
            ]
            .iter()
            .enumerate()
            {
                let path = format!("/syntax/colors/{language}/{category}");
                if let Some(raw) = value.pointer(&path) {
                    let parsed = raw.as_array().and_then(|rgba| {
                        let v = rgba.iter().map(Value::as_u64).collect::<Option<Vec<_>>>()?;
                        (v.len() == 4 && v.iter().all(|x| *x <= 255)).then(|| {
                            Color32::from_rgba_unmultiplied(
                                v[0] as u8, v[1] as u8, v[2] as u8, v[3] as u8,
                            )
                        })
                    });
                    if let Some(color) = parsed {
                        prefs.syntax_colors[language_index][category_index] = color;
                    } else {
                        self.warnings.push(format!(
                            "syntax.colors.{language}.{category}の値が不正です。既定値を使います"
                        ));
                    }
                }
            }
        }
        Ok(prefs)
    }

    pub fn save(&mut self, prefs: &Preferences) -> io::Result<()> {
        self.save_inner(prefs, false)
    }

    pub fn recreate_defaults(&mut self, prefs: &Preferences) -> io::Result<()> {
        self.save_inner(prefs, true)
    }

    fn save_inner(&mut self, prefs: &Preferences, recovering: bool) -> io::Result<()> {
        if self.protected.is_some() && !recovering {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "設定ファイルは保護状態です。既定値での明示的な再作成が必要です",
            ));
        }
        self.check_external_change(recovering)?;
        prefs.validate()?;
        let mut unknown = self.unknown.clone();
        if !unknown.is_object() {
            unknown = Value::Object(Map::new());
        }
        let root = unknown.as_object_mut().unwrap();
        root.insert("schema_version".into(), 1.into());
        let general = object_entry(root, "general")?;
        general.insert(
            "start_mode".into(),
            if prefs.start_normal {
                "NORMAL"
            } else {
                "INSERT"
            }
            .into(),
        );
        let a = object_entry(root, "appearance")?;
        a.insert("ui_size".into(), prefs.ui_size.into());
        a.insert("editor_size".into(), prefs.editor_size.into());
        a.insert("line_numbers".into(), prefs.line_numbers.into());
        a.insert("ruler".into(), prefs.ruler.into());
        a.insert("eof_marker".into(), prefs.eof_marker.into());
        a.insert("current_line".into(), prefs.current_line.into());
        a.insert("title_modified".into(), prefs.title_modified.into());
        a.insert("title_version".into(), prefs.title_version.into());
        a.insert("title_encoding".into(), prefs.title_encoding.into());
        a.insert("title_line_ending".into(), prefs.title_line_ending.into());
        a.insert(
            "title_full_path_duplicates".into(),
            prefs.title_full_path_duplicates.into(),
        );
        let editing = object_entry(root, "editing")?;
        editing.insert("tab_width".into(), prefs.tab_width.into());
        editing.insert("indent_width".into(), prefs.indent_width.into());
        editing.insert("alignment_width".into(), prefs.alignment_width.into());
        let search = object_entry(root, "search")?;
        search.insert("case_sensitive".into(), prefs.case_sensitive.into());
        search.insert("wrap".into(), prefs.search_wrap.into());
        search.insert("gui_regex".into(), prefs.gui_regex.into());
        let vi = object_entry(root, "vi")?;
        vi.insert("magic".into(), prefs.vi_magic.into());
        let f = object_entry(root, "files")?;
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
        let markdown = object_entry(root, "markdown")?;
        markdown.insert(
            "open_on_file_open".into(),
            prefs.markdown_open_on_file_open.into(),
        );
        let syntax = object_entry(root, "syntax")?;
        let colors = syntax
            .entry("colors")
            .or_insert_with(|| Value::Object(Map::new()));
        if !colors.is_object() {
            *colors = Value::Object(Map::new());
        }
        let colors = colors.as_object_mut().expect("object was just assigned");
        for (language_index, language) in ["c", "python", "bash"].iter().enumerate() {
            let entry = colors
                .entry(*language)
                .or_insert_with(|| Value::Object(Map::new()));
            if !entry.is_object() {
                *entry = Value::Object(Map::new());
            }
            let entry = entry.as_object_mut().expect("object was just assigned");
            for (category_index, category) in [
                "keyword",
                "line_comment",
                "block_comment",
                "string",
                "character",
                "preprocessor",
                "operator",
            ]
            .iter()
            .enumerate()
            {
                let color = prefs.syntax_colors[language_index][category_index];
                entry.insert(
                    (*category).into(),
                    Value::Array(vec![
                        color.r().into(),
                        color.g().into(),
                        color.b().into(),
                        color.a().into(),
                    ]),
                );
            }
        }
        let parent = self
            .path
            .parent()
            .ok_or_else(|| io::Error::other("設定保存先がありません"))?;
        fs::create_dir_all(parent)?;
        let bytes = serde_json::to_vec_pretty(&unknown).map_err(io::Error::other)?;
        let temp = unique_sibling(&self.path, "tmp")?;
        let temp_result = if self.failpoint == Some(SaveFailpoint::TempWrite) {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "注入した一時ファイル書込失敗",
            ))
        } else {
            write_new_synced(&temp, &bytes)
        };
        if let Err(error) = temp_result {
            let _ = fs::remove_file(&temp);
            return Err(error);
        }
        let original = match &self.baseline {
            Baseline::Bytes(bytes) => Some(bytes.clone()),
            Baseline::Missing => None,
            Baseline::Unreadable if recovering => match fs::read(&self.path) {
                Ok(bytes) => Some(bytes),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => {
                    let _ = fs::remove_file(&temp);
                    return Err(error);
                }
            },
            Baseline::Unreadable => None,
        };
        let backup = if let Some(original) = original {
            let backup = unique_sibling(&self.path, "bak")?;
            let backup_result = if self.failpoint == Some(SaveFailpoint::Backup) {
                Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "注入したバックアップ失敗",
                ))
            } else {
                write_new_synced(&backup, &original)
            };
            if let Err(error) = backup_result {
                let _ = fs::remove_file(&temp);
                return Err(io::Error::new(
                    error.kind(),
                    format!("設定バックアップを作成できません — {error}"),
                ));
            }
            Some(backup)
        } else {
            None
        };
        if let Err(error) = self.check_external_change(recovering) {
            let _ = fs::remove_file(&temp);
            if let Some(path) = &backup {
                let _ = fs::remove_file(path);
            }
            return Err(error);
        }
        if self.path.exists()
            && let Err(error) = fs::remove_file(&self.path)
        {
            let _ = fs::remove_file(&temp);
            let recovery = backup
                .as_ref()
                .map(|path| format!("。復旧用バックアップ: {}", path.display()))
                .unwrap_or_default();
            return Err(io::Error::new(
                error.kind(),
                format!("設定ファイルを置換できません — {error}{recovery}"),
            ));
        }
        let replace_result = match self.failpoint {
            Some(SaveFailpoint::Replace | SaveFailpoint::ReplaceAndRestore) => {
                Err(io::Error::other("注入した置換失敗"))
            }
            _ => fs::rename(&temp, &self.path),
        };
        if let Err(error) = replace_result {
            let _ = fs::remove_file(&temp);
            let restored = self.failpoint != Some(SaveFailpoint::ReplaceAndRestore)
                && backup
                    .as_ref()
                    .is_some_and(|path| fs::copy(path, &self.path).is_ok());
            let recovery = backup
                .as_ref()
                .map(|path| {
                    if restored {
                        format!(
                            "。元の設定を復元しました（バックアップ: {}）",
                            path.display()
                        )
                    } else {
                        format!("。復旧用バックアップ: {}", path.display())
                    }
                })
                .unwrap_or_default();
            return Err(io::Error::new(
                error.kind(),
                format!("設定ファイルを置換できません — {error}{recovery}"),
            ));
        }
        self.unknown = unknown;
        self.baseline = Baseline::Bytes(bytes);
        self.protected = None;
        self.warnings.clear();
        Ok(())
    }

    fn check_external_change(&self, recovering: bool) -> io::Result<()> {
        let current = fs::read(&self.path);
        let matches = match (&self.baseline, current) {
            (Baseline::Missing, Err(error)) if error.kind() == io::ErrorKind::NotFound => true,
            (Baseline::Bytes(expected), Ok(actual)) => *expected == actual,
            (Baseline::Unreadable, _) if recovering => true,
            _ => false,
        };
        if matches {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "設定画面を開いた後にsettings.jsonが変更されました。再読込してから適用してください",
            ))
        }
    }
}

fn unique_sibling(path: &std::path::Path, suffix: &str) -> io::Result<PathBuf> {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs();
    unique_sibling_with_timestamp(path, suffix, &format_timestamp(seconds))
}

fn unique_sibling_with_timestamp(
    path: &std::path::Path,
    suffix: &str,
    timestamp: &str,
) -> io::Result<PathBuf> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("設定保存先がありません"))?;
    let stem = path
        .file_name()
        .ok_or_else(|| io::Error::other("設定ファイル名がありません"))?
        .to_string_lossy();
    for serial in 0..1000_u32 {
        let candidate = parent.join(format!(
            "{stem}.{suffix}-{timestamp}-{}-{serial}",
            std::process::id()
        ));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "一意な設定用ファイル名を作れません",
    ))
}

fn format_timestamp(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let time = seconds % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        time / 3_600,
        time / 60 % 60,
        time % 60
    )
}

fn object_entry<'a>(
    root: &'a mut Map<String, Value>,
    key: &str,
) -> io::Result<&'a mut Map<String, Value>> {
    let value = root.entry(key).or_insert_with(|| Value::Object(Map::new()));
    if !value.is_object() {
        *value = Value::Object(Map::new());
    }
    Ok(value.as_object_mut().expect("object was just assigned"))
}

fn write_new_synced(path: &std::path::Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_draft_validates_all_bounds_and_clears_errors_after_correction() {
        let mut preferences = Preferences::default();
        let mut numbers = IntegerDraft::from_preferences(&preferences);
        let valid_values = [
            (IntegerField::UiSize, "16", "32"),
            (IntegerField::EditorSize, "12", "72"),
            (IntegerField::TabWidth, "1", "16"),
            (IntegerField::IndentWidth, "1", "16"),
            (IntegerField::AlignmentWidth, "20", "1000"),
        ];
        for (field, minimum, maximum) in valid_values {
            *numbers.text_mut(field) = minimum.to_owned();
            assert!(numbers.validate_field(field, &mut preferences));
            *numbers.text_mut(field) = maximum.to_owned();
            assert!(numbers.validate_field(field, &mut preferences));
            assert!(numbers.error(field).is_none());
        }
        assert_eq!(preferences.ui_size, 32);
        assert_eq!(preferences.editor_size, 72);
        assert_eq!(preferences.tab_width, 16);
        assert_eq!(preferences.indent_width, 16);
        assert_eq!(preferences.alignment_width, 1000);

        let invalid_values = [
            (IntegerField::UiSize, "99"),
            (IntegerField::EditorSize, ""),
            (IntegerField::TabWidth, "1.5"),
            (IntegerField::IndentWidth, "abc"),
            (IntegerField::AlignmentWidth, "1001"),
        ];
        for (field, invalid) in invalid_values {
            *numbers.text_mut(field) = invalid.to_owned();
            assert!(!numbers.validate_field(field, &mut preferences));
            assert!(numbers.error(field).is_some());
        }
        assert_eq!(preferences.ui_size, 32);
        assert_eq!(preferences.editor_size, 72);
        assert_eq!(preferences.tab_width, 16);
        assert_eq!(preferences.indent_width, 16);
        assert_eq!(preferences.alignment_width, 1000);
        assert_eq!(
            numbers.validate_all(&mut preferences),
            Some(IntegerField::UiSize)
        );

        for (field, corrected) in [
            (IntegerField::UiSize, "24"),
            (IntegerField::EditorSize, "30"),
            (IntegerField::TabWidth, "4"),
            (IntegerField::IndentWidth, "4"),
            (IntegerField::AlignmentWidth, "80"),
        ] {
            *numbers.text_mut(field) = corrected.to_owned();
        }
        assert_eq!(numbers.validate_all(&mut preferences), None);
        assert!(
            IntegerField::ALL
                .into_iter()
                .all(|field| numbers.error(field).is_none())
        );
    }

    #[test]
    fn syntax_colors_round_trip_through_settings_json() {
        let dir = std::env::temp_dir().join(format!(
            "openvivi-syntax-settings-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut store = SettingsStore::at(dir.join("settings.json"));
        store.unknown = serde_json::json!({"future": {"keep": true}});
        let mut prefs = Preferences::default();
        prefs.syntax_colors[0][4] = Color32::from_rgb(90, 20, 150);
        prefs.syntax_colors[2][6] = Color32::from_rgb(194, 96, 0);
        store.save(&prefs).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.syntax_colors[0][4], prefs.syntax_colors[0][4]);
        assert_eq!(loaded.syntax_colors[2][6], prefs.syntax_colors[2][6]);
        let saved: Value = serde_json::from_slice(&fs::read(&store.path).unwrap()).unwrap();
        assert_eq!(saved.pointer("/future/keep"), Some(&Value::Bool(true)));
        assert_eq!(
            loaded.syntax_colors[1][4],
            Preferences::default().syntax_colors[1][4]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn low_contrast_colors_are_rejected() {
        let mut colors = Preferences::default().syntax_colors;
        colors[0][0] = Color32::WHITE;
        assert!(!valid_syntax_colors(&colors));
    }

    #[test]
    fn backup_timestamps_are_readable_utc_dates() {
        assert_eq!(format_timestamp(0), "19700101-000000");
        assert_eq!(format_timestamp(1_704_067_200), "20240101-000000");
    }

    #[test]
    fn backup_name_collision_uses_next_serial() {
        let dir = temp_settings_dir("settings-backup-collision");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let timestamp = "20240101-000000";
        let first = dir.join(format!(
            "settings.json.bak-{timestamp}-{}-0",
            std::process::id()
        ));
        fs::write(&first, b"existing backup").unwrap();
        let next = unique_sibling_with_timestamp(&path, "bak", timestamp).unwrap();
        assert_eq!(
            next.file_name().unwrap().to_string_lossy(),
            format!("settings.json.bak-{timestamp}-{}-1", std::process::id())
        );
        fs::remove_dir_all(dir).unwrap();
    }

    fn temp_settings_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "openvivi-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn malformed_settings_are_protected_until_explicit_recovery() {
        let dir = temp_settings_dir("settings-protected");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(&path, b"not json").unwrap();
        let mut store = SettingsStore::at(path.clone());
        assert!(store.load().is_err());
        assert!(store.is_protected());
        assert!(store.save(&Preferences::default()).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"not json");

        store.recreate_defaults(&Preferences::default()).unwrap();
        assert!(!store.is_protected());
        assert!(
            fs::read_dir(&dir)
                .unwrap()
                .filter_map(Result::ok)
                .any(|entry| entry.file_name().to_string_lossy().contains(".bak-"))
        );
        assert_eq!(store.load().unwrap(), Preferences::default());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unsupported_settings_shapes_are_protected() {
        let dir = temp_settings_dir("settings-protected-shapes");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        for raw in [
            br#"[]"#.as_slice(),
            br#"{"schema_version":"1"}"#.as_slice(),
            br#"{"schema_version":-1}"#.as_slice(),
            br#"{"schema_version":2}"#.as_slice(),
        ] {
            fs::write(&path, raw).unwrap();
            let mut store = SettingsStore::at(path.clone());
            assert!(store.load().is_err());
            assert!(store.is_protected());
            assert!(store.save(&Preferences::default()).is_err());
            assert_eq!(fs::read(&path).unwrap(), raw);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn external_settings_changes_block_stale_overwrites() {
        let dir = temp_settings_dir("settings-conflict");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut store = SettingsStore::at(path.clone());
        store.load().unwrap();
        fs::write(&path, br#"{"schema_version":1,"external":true}"#).unwrap();
        let changed = Preferences {
            line_numbers: false,
            ..Preferences::default()
        };
        assert!(store.save(&changed).is_err());
        assert!(fs::read_to_string(path).unwrap().contains("external"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn external_deletion_and_edit_block_stale_overwrites() {
        let dir = temp_settings_dir("settings-conflict-edit-delete");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(&path, br#"{"schema_version":1}"#).unwrap();
        let mut store = SettingsStore::at(path.clone());
        store.load().unwrap();
        fs::write(&path, br#"{"schema_version":1,"other":true}"#).unwrap();
        assert!(store.save(&Preferences::default()).is_err());
        fs::remove_file(&path).unwrap();
        assert!(store.save(&Preferences::default()).is_err());
        assert!(!path.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    fn existing_settings_store(label: &str) -> (PathBuf, SettingsStore, Vec<u8>) {
        let dir = temp_settings_dir(label);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let original = br#"{"schema_version":1,"keep":"original"}"#.to_vec();
        fs::write(&path, &original).unwrap();
        let mut store = SettingsStore::at(path.clone());
        store.load().unwrap();
        (path, store, original)
    }

    #[test]
    fn injected_backup_failure_preserves_old_settings_and_skips_apply() {
        let (path, mut store, original) = existing_settings_store("settings-backup-failure");
        store.failpoint = Some(SaveFailpoint::Backup);
        let changed = Preferences {
            line_numbers: false,
            ..Preferences::default()
        };
        let error = store.save(&changed).unwrap_err();
        assert!(error.to_string().contains("バックアップ"));
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(store.load().unwrap().line_numbers);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn injected_temp_write_failure_preserves_old_settings_and_cleans_temp_file() {
        let (path, mut store, original) = existing_settings_store("settings-temp-write-failure");
        store.failpoint = Some(SaveFailpoint::TempWrite);
        assert!(store.save(&Preferences::default()).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(
            fs::read_dir(path.parent().unwrap())
                .unwrap()
                .filter_map(Result::ok)
                .all(|entry| !entry.file_name().to_string_lossy().contains(".tmp-"))
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn injected_replace_failure_restores_old_settings_from_backup() {
        let (path, mut store, original) = existing_settings_store("settings-replace-failure");
        store.failpoint = Some(SaveFailpoint::Replace);
        let error = store.save(&Preferences::default()).unwrap_err();
        assert!(error.to_string().contains("元の設定を復元しました"));
        assert_eq!(fs::read(&path).unwrap(), original);
        let backup = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .find(|entry| entry.file_name().to_string_lossy().contains(".bak-"))
            .expect("backup remains available");
        assert_eq!(fs::read(backup.path()).unwrap(), original);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn failed_restore_reports_backup_path_and_keeps_backup_bytes() {
        let (path, mut store, original) = existing_settings_store("settings-restore-failure");
        store.failpoint = Some(SaveFailpoint::ReplaceAndRestore);
        let error = store.save(&Preferences::default()).unwrap_err();
        assert!(error.to_string().contains("復旧用バックアップ:"));
        assert!(!path.exists());
        let backup = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .find(|entry| entry.file_name().to_string_lossy().contains(".bak-"))
            .expect("manual recovery backup remains");
        assert!(
            error
                .to_string()
                .contains(&backup.path().display().to_string())
        );
        assert_eq!(fs::read(backup.path()).unwrap(), original);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn all_preferences_round_trip_and_unknown_values_survive() {
        let dir = temp_settings_dir("settings-round-trip");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(&path, br#"{"schema_version":1,"future":{"nested":[1,"keep"]},"appearance":{"future_flag":"keep"}}"#).unwrap();
        let mut store = SettingsStore::at(path.clone());
        let _ = store.load().unwrap();
        let prefs = Preferences {
            start_normal: true,
            ui_size: 24,
            editor_size: 42,
            line_numbers: false,
            ruler: false,
            eof_marker: false,
            current_line: false,
            title_modified: true,
            title_version: true,
            title_encoding: true,
            title_line_ending: true,
            title_full_path_duplicates: false,
            tab_width: 8,
            indent_width: 2,
            alignment_width: 96,
            case_sensitive: true,
            search_wrap: false,
            gui_regex: true,
            vi_magic: false,
            new_encoding: Encoding::ShiftJis,
            new_line_ending: NewLineEnding::Crlf,
            markdown_open_on_file_open: true,
            ..Preferences::default()
        };
        store.save(&prefs).unwrap();
        assert_eq!(store.load().unwrap(), prefs);
        let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(
            saved.pointer("/future/nested/1"),
            Some(&Value::String("keep".into()))
        );
        assert_eq!(
            saved.pointer("/appearance/future_flag"),
            Some(&Value::String("keep".into()))
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_known_section_is_warned_and_replaced_on_save() {
        let dir = temp_settings_dir("settings-invalid-section");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(
            &path,
            br#"{"schema_version":1,"appearance":false,"future":true}"#,
        )
        .unwrap();
        let mut store = SettingsStore::at(path.clone());
        assert_eq!(store.load().unwrap(), Preferences::default());
        assert!(
            store
                .warnings()
                .iter()
                .any(|warning| warning.contains("appearance"))
        );
        store.save(&Preferences::default()).unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert!(saved.pointer("/appearance/line_numbers").is_some());
        assert_eq!(saved.get("future"), Some(&Value::Bool(true)));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_known_values_default_individually_and_report_warnings() {
        let dir = temp_settings_dir("settings-invalid-values");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(
            &path,
            br#"{"schema_version":1,"appearance":{"line_numbers":"yes","ruler":false,"ui_size":99},"future":7}"#,
        )
        .unwrap();
        let mut store = SettingsStore::at(path.clone());
        let loaded = store.load().unwrap();
        assert!(loaded.line_numbers);
        assert!(!loaded.ruler);
        assert_eq!(loaded.ui_size, Preferences::default().ui_size);
        assert!(
            store
                .warnings()
                .iter()
                .any(|warning| warning.contains("line_numbers"))
        );
        assert!(
            store
                .warnings()
                .iter()
                .any(|warning| warning.contains("ui_size"))
        );
        store.save(&loaded).unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(saved.get("future"), Some(&Value::from(7)));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reload_accepts_external_file_as_new_save_baseline() {
        let dir = temp_settings_dir("settings-reload-baseline");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        fs::write(
            &path,
            br#"{"schema_version":1,"appearance":{"line_numbers":true}}"#,
        )
        .unwrap();
        let mut store = SettingsStore::at(path.clone());
        store.load().unwrap();
        fs::write(
            &path,
            br#"{"schema_version":1,"appearance":{"line_numbers":false},"from_external":true}"#,
        )
        .unwrap();
        assert!(store.save(&Preferences::default()).is_err());
        let reloaded = store.load().unwrap();
        assert!(!reloaded.line_numbers);
        let updated = Preferences {
            line_numbers: true,
            ..reloaded
        };
        store.save(&updated).unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(
            saved.pointer("/appearance/line_numbers"),
            Some(&Value::Bool(true))
        );
        assert_eq!(saved.get("from_external"), Some(&Value::Bool(true)));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn out_of_range_preferences_are_rejected_before_file_changes() {
        let dir = temp_settings_dir("settings-range-validation");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut store = SettingsStore::at(path.clone());
        let prefs = Preferences {
            tab_width: 0,
            ..Preferences::default()
        };
        assert_eq!(
            store.save(&prefs).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert!(!path.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn applying_preferences_updates_global_and_new_document_defaults() {
        let mut editor = super::super::Editor::default();
        let preferences = Preferences {
            start_normal: false,
            line_numbers: false,
            tab_width: 8,
            case_sensitive: true,
            search_wrap: false,
            ..Preferences::default()
        };
        preferences.apply(&mut editor);
        assert!(!editor.tabs[0].show_line_numbers.0);
        assert_eq!(editor.tabs[0].effective_tab_width(), 8);
        assert_eq!(editor.tabs[0].mode, super::super::Mode::Normal);
        assert!(!editor.tools.search.vi_case());
        assert!(editor.tools.search.vi_wrap());

        editor.add(crate::document::Document::default());
        assert_eq!(editor.tabs[editor.active].mode, super::super::Mode::Insert);
        assert!(!editor.tabs[editor.active].show_line_numbers.0);
        assert_eq!(editor.tabs[editor.active].effective_tab_width(), 8);
    }

    #[test]
    fn failed_settings_save_does_not_apply_partial_runtime_changes() {
        let (path, mut store, _) = existing_settings_store("settings-runtime-atomicity");
        store.failpoint = Some(SaveFailpoint::Backup);
        let mut editor = super::super::Editor {
            settings_store: store,
            ..super::super::Editor::default()
        };
        let before = editor.preferences.clone();
        let draft = Preferences {
            line_numbers: false,
            tab_width: 8,
            ..Preferences::default()
        };
        assert!(editor.save_and_apply_preferences(&draft).is_err());
        assert_eq!(editor.preferences, before);
        assert!(editor.tabs[0].show_line_numbers.0);
        assert_eq!(editor.tabs[0].effective_tab_width(), 4);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}

mod ui;
