use super::super::Editor;
use crate::document::Document;
use eframe::egui::*;

fn draw_settings_category(ui: &mut Ui, draft: &mut super::Preferences, category: usize) {
    match category {
        0 => {
            ui.heading("全般");
            ComboBox::from_label("新規文書の開始モード")
                .selected_text(if draft.start_normal {
                    "NORMAL"
                } else {
                    "INSERT"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut draft.start_normal, false, "INSERT");
                    ui.selectable_value(&mut draft.start_normal, true, "NORMAL");
                });
            let mut confirm_discard = true;
            ui.add_enabled(
                false,
                Checkbox::new(&mut confirm_discard, "未保存文書の破棄を確認（常時オン）"),
            );
        }
        1 => {
            ui.heading("表示・フォント");
            ui.horizontal(|ui| {
                ui.label("UI文字サイズ");
                ui.add(
                    DragValue::new(&mut draft.ui_size)
                        .range(16..=32)
                        .suffix(" px"),
                );
            });
            ui.horizontal(|ui| {
                ui.label("本文文字サイズ");
                ui.add(
                    DragValue::new(&mut draft.editor_size)
                        .range(12..=72)
                        .suffix(" px"),
                );
            });
            ui.checkbox(&mut draft.line_numbers, "行番号を表示");
            ui.checkbox(&mut draft.ruler, "水平ルーラーを表示");
            ui.checkbox(&mut draft.eof_marker, "[EOF]を表示");
            ui.checkbox(&mut draft.current_line, "現在行の下線を表示");
            ui.checkbox(&mut draft.title_modified, "タイトルに変更印を表示");
            ui.checkbox(&mut draft.title_version, "タイトルにバージョンを表示");
            ui.checkbox(&mut draft.title_encoding, "タイトルに保存文字コードを表示");
            ui.checkbox(&mut draft.title_line_ending, "タイトルに改行コードを表示");
            ui.checkbox(
                &mut draft.title_full_path_duplicates,
                "同名ファイルにフルパスを表示",
            );
        }
        2 => {
            ui.heading("編集");
            ui.horizontal(|ui| {
                ui.label("タブ表示幅");
                ui.add(DragValue::new(&mut draft.tab_width).range(1..=16));
            });
            ui.horizontal(|ui| {
                ui.label("整形インデント幅");
                ui.add(DragValue::new(&mut draft.indent_width).range(1..=16));
            });
            ui.horizontal(|ui| {
                ui.label("揃え幅");
                ui.add(
                    DragValue::new(&mut draft.alignment_width)
                        .range(20..=1000)
                        .suffix(" 桁"),
                );
            });
        }
        3 => {
            ui.heading("Vi・検索");
            ui.checkbox(&mut draft.case_sensitive, "検索で大文字小文字を区別");
            ui.checkbox(&mut draft.search_wrap, "末尾・先頭で折り返す");
            ui.checkbox(&mut draft.gui_regex, "GUI検索で正規表現を使う");
            ui.checkbox(&mut draft.vi_magic, "Vi検索の括弧をmagicとして扱う");
        }
        4 => {
            ui.heading("新規文書・保存");
            ComboBox::from_label("保存文字コード")
                .selected_text(draft.new_encoding.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut draft.new_encoding,
                        crate::document::Encoding::Utf8,
                        "UTF-8",
                    );
                    ui.selectable_value(
                        &mut draft.new_encoding,
                        crate::document::Encoding::Utf8Bom,
                        "UTF-8 BOM",
                    );
                    ui.selectable_value(
                        &mut draft.new_encoding,
                        crate::document::Encoding::ShiftJis,
                        "Shift_JIS",
                    );
                });
            ComboBox::from_label("改行形式")
                .selected_text(match draft.new_line_ending {
                    super::NewLineEnding::Os => "OS標準",
                    super::NewLineEnding::Lf => "LF",
                    super::NewLineEnding::Crlf => "CRLF",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut draft.new_line_ending,
                        super::NewLineEnding::Os,
                        "OS標準",
                    );
                    ui.selectable_value(&mut draft.new_line_ending, super::NewLineEnding::Lf, "LF");
                    ui.selectable_value(
                        &mut draft.new_line_ending,
                        super::NewLineEnding::Crlf,
                        "CRLF",
                    );
                });
        }
        5 => {
            ui.heading("Markdown");
            ui.checkbox(
                &mut draft.markdown_open_on_file_open,
                "Markdownファイルを開いたときプレビューも表示",
            );
        }
        _ => {
            ui.heading("履歴");
            ui.label("最近のファイルは最大10件です。ピン留めは消去されません。");
        }
    }
}

fn reset_settings_draft(draft: &mut super::Preferences) {
    *draft = super::Preferences::default();
}

impl Editor {
    fn clear_recent_history(&mut self) -> std::io::Result<()> {
        self.recent.clear()
    }

    pub(in crate::editor) fn settings_ui(&mut self, ctx: &Context) {
        use eframe::egui::*;
        let Some(mut draft) = self.settings_draft.clone() else {
            return;
        };
        if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            self.settings_draft = None;
            self.settings_recovery_confirm = false;
            self.settings_history_confirm = false;
            return;
        }
        let category_delta = ctx.input_mut(|input| {
            if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                1_isize
            } else if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                -1
            } else {
                0
            }
        });
        if category_delta != 0 {
            self.settings_category =
                (self.settings_category as isize + category_delta).clamp(0, 6) as usize;
        }
        let mut open = true;
        let mut apply = false;
        let mut close = false;
        let mut reload = false;
        let mut recover = false;
        let mut clear_history = false;
        let categories = [
            "全般",
            "表示・フォント",
            "編集",
            "Vi・検索",
            "新規文書・保存",
            "Markdown",
            "履歴",
        ];
        let protected = self.settings_store.is_protected();
        let protection_message = self.settings_store.protection_message().map(str::to_owned);
        let warnings = self.settings_store.warnings().to_vec();
        let screen = ctx.screen_rect().size();
        let max_size = vec2(
            (screen.x - 32.).clamp(360., 960.),
            (screen.y - 96.).clamp(180., 680.),
        );
        let window_size = vec2(720_f32.min(max_size.x), 560_f32.min(max_size.y));
        let content_height = (screen.y - 240.).clamp(180., 440.);
        Window::new("環境設定")
            .id(Id::new("environment-settings"))
            .collapsible(false)
            .resizable(false)
            .default_size(window_size)
            .fixed_size(window_size)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_min_size(window_size - vec2(40., 80.));
                ui.horizontal_top(|ui| {
                    let content_width = (window_size.x - 180.).max(180.);
                    ui.vertical(|ui| {
                        for (index, category) in categories.iter().enumerate() {
                            ui.selectable_value(&mut self.settings_category, index, *category);
                        }
                    });
                    ui.separator();
                    ScrollArea::vertical()
                        .auto_shrink([false, true])
                        .min_scrolled_width(content_width)
                        .max_width(content_width)
                        .min_scrolled_height((content_height - 80.).max(140.))
                        .max_height(content_height)
                        .id_salt("settings-items")
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
                                ui.set_width(content_width);
                                if protected {
                                    ui.colored_label(
                                        Color32::DARK_RED,
                                        "設定ファイルを保護しています。通常の保存はできません。",
                                    );
                                    if let Some(message) = &protection_message {
                                        ui.label(message);
                                    }
                                }
                                for warning in &warnings {
                                    ui.colored_label(Color32::YELLOW, warning);
                                }
                                ui.add_enabled_ui(!protected, |ui| {
                                    draw_settings_category(ui, &mut draft, self.settings_category);
                                });
                                if !protected && self.error.contains("変更されました") {
                                    ui.colored_label(Color32::DARK_RED, &self.error);
                                    if ui.button("外部設定を再読み込み").clicked() {
                                        reload = true;
                                    }
                                }
                                if self.settings_category == 6 && !protected {
                                    ui.separator();
                                    ui.label("履歴の消去はすぐに実行され、取り消せません。");
                                    if ui.button("最近のファイルを消去…").clicked() {
                                        self.settings_history_confirm = true;
                                    }
                                }
                            });
                        });
                });
                ui.horizontal(|ui| {
                    if ui.button("既定値に戻す").clicked() {
                        reset_settings_draft(&mut draft);
                    }
                    if ui.add_enabled(!protected, Button::new("適用")).clicked() {
                        apply = true;
                    }
                    if ui.add_enabled(!protected, Button::new("OK")).clicked() {
                        apply = true;
                        close = true;
                    }
                    if protected && ui.button("既定値で再作成…").clicked() {
                        self.settings_recovery_confirm = true;
                    }
                    if ui.button("キャンセル").clicked() {
                        close = true;
                    }
                });
            });
        if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
            && !ctx.wants_keyboard_input()
        {
            apply = true;
            close = true;
        }
        self.settings_draft = Some(draft.clone());
        if reload {
            match self.settings_store.load() {
                Ok(preferences) => {
                    self.settings_draft = Some(preferences);
                    self.error = self.settings_store.warnings().join("; ");
                }
                Err(error) => self.error = error.to_string(),
            }
        }
        if apply {
            match self.save_and_apply_preferences(&draft) {
                Ok(()) => {
                    self.settings_draft = Some(draft);
                    self.error.clear();
                }
                Err(error) => {
                    self.error = format!("設定保存失敗 — {error}");
                    close = false;
                }
            }
        }
        if !open || close {
            self.settings_draft = None;
        }
        if self.settings_recovery_confirm {
            let mut confirm_open = true;
            Window::new("設定を既定値で再作成")
                .collapsible(false)
                .resizable(false)
                .open(&mut confirm_open)
                .show(ctx, |ui| {
                    ui.label("現在の設定ファイルをバックアップし、全設定を既定値で置き換えます。続けますか？");
                    ui.horizontal(|ui| {
                        if ui.button("再作成").clicked() {
                            recover = true;
                            self.settings_recovery_confirm = false;
                        }
                        if ui.button("キャンセル").clicked() {
                            self.settings_recovery_confirm = false;
                        }
                    });
                });
            if !confirm_open {
                self.settings_recovery_confirm = false;
            }
        }
        if recover {
            let defaults = super::Preferences::default();
            match self.settings_store.recreate_defaults(&defaults) {
                Ok(()) => {
                    defaults.apply(self);
                    self.vi.magic = defaults.vi_magic;
                    self.settings_draft = Some(defaults);
                    self.error.clear();
                }
                Err(error) => self.error = format!("設定復旧失敗 — {error}"),
            }
        }
        if self.settings_history_confirm {
            let mut confirm_open = true;
            Window::new("最近のファイルを消去")
                .collapsible(false)
                .resizable(false)
                .open(&mut confirm_open)
                .show(ctx, |ui| {
                    ui.label(
                        "最近のファイル一覧だけを消去します。ピン留めと文書ファイルは残ります。",
                    );
                    ui.horizontal(|ui| {
                        if ui.button("消去").clicked() {
                            clear_history = true;
                            self.settings_history_confirm = false;
                        }
                        if ui.button("キャンセル").clicked() {
                            self.settings_history_confirm = false;
                        }
                    });
                });
            if !confirm_open {
                self.settings_history_confirm = false;
            }
        }
        if clear_history && let Err(error) = self.clear_recent_history() {
            self.error = format!("最近のファイルを消去できません — {error}");
        }
    }
    pub(in crate::editor) fn color_settings_ui(&mut self, ctx: &Context) {
        use eframe::egui::*;
        if !self.color_settings_open {
            return;
        }
        if ctx.input_mut(|input| {
            input.consume_key(eframe::egui::Modifiers::NONE, eframe::egui::Key::Escape)
        }) {
            self.color_settings_open = false;
            self.color_draft = None;
            return;
        }
        let mut open = true;
        let mut apply = false;
        let mut close = false;
        let mut colors = self.color_draft.unwrap_or(self.preferences.syntax_colors);
        let categories = [
            "予約語",
            "行コメント",
            "ブロックコメント",
            "文字列",
            "文字定数",
            "プリプロセッサ",
            "演算子",
        ];
        let languages = ["C", "Python", "Bash"];
        Window::new("カラー設定")
            .id(Id::new("syntax-color-settings"))
            .collapsible(false)
            .resizable(true)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("対象言語");
                    ComboBox::from_id_salt("syntax-color-language")
                        .selected_text(languages[self.color_language])
                        .show_ui(ui, |ui| {
                            for (index, language) in languages.iter().enumerate() {
                                ui.selectable_value(&mut self.color_language, index, *language);
                            }
                        });
                });
                if self.color_language != 0 && matches!(self.color_category, 2 | 4 | 5) {
                    self.color_category = 0;
                }
                ui.horizontal_wrapped(|ui| {
                    for (index, category) in categories.iter().enumerate() {
                        let supported = self.color_language == 0 || !matches!(index, 2 | 4 | 5);
                        ui.add_enabled(
                            supported,
                            SelectableLabel::new(self.color_category == index, *category),
                        )
                        .clicked()
                        .then(|| self.color_category = index);
                    }
                });
                let color = &mut colors[self.color_language][self.color_category];
                ui.horizontal(|ui| {
                    ui.label("色");
                    ui.color_edit_button_srgba(color);
                    ui.label("RGBA");
                    let [mut r, mut g, mut b, mut a] = color.to_array();
                    ui.add(DragValue::new(&mut r).range(0..=255));
                    ui.add(DragValue::new(&mut g).range(0..=255));
                    ui.add(DragValue::new(&mut b).range(0..=255));
                    ui.add(DragValue::new(&mut a).range(0..=255));
                    *color = Color32::from_rgba_unmultiplied(r, g, b, a);
                });
                ui.label(RichText::new("予約語 コメント 文字列 a += b && c").color(*color));
                ui.horizontal(|ui| {
                    if ui.button("標準").clicked() {
                        colors[self.color_language][self.color_category] =
                            super::Preferences::default().syntax_colors[self.color_language]
                                [self.color_category];
                    }
                    if ui.button("定義済").clicked() {
                        colors[self.color_language][self.color_category] =
                            self.color_defined[self.color_language][self.color_category];
                    }
                    if ui.button("適用").clicked() {
                        apply = true;
                    }
                    if ui.button("OK").clicked() {
                        apply = true;
                        close = true;
                    }
                    if ui.button("キャンセル").clicked() {
                        close = true;
                    }
                });
            });
        if apply {
            let mut draft = self.preferences.clone();
            draft.syntax_colors = colors;
            if !super::valid_syntax_colors(&colors) {
                self.error =
                    "色のコントラストが不足しています。背景上で読める色を指定してください".into();
            } else {
                match self.settings_store.save(&draft) {
                    Ok(()) => {
                        self.preferences = draft;
                        self.color_defined = colors;
                        self.color_draft = Some(colors);
                        self.error.clear();
                    }
                    Err(error) => self.error = format!("カラー設定の保存失敗 — {error}"),
                }
            }
        }
        self.color_draft = Some(colors);
        if !open || close {
            self.color_settings_open = false;
            self.color_draft = None;
        }
    }
    pub(in crate::editor) fn encoding_retry_ui(&mut self, ctx: &Context) {
        use eframe::egui::*;
        let Some(path) = self.encoding_retry.clone() else {
            return;
        };
        let mut open = true;
        let mut choice = None;
        Window::new("文字コードを選択")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(format!(
                    "{} を開く文字コードを選択してください",
                    path.display()
                ));
                if ui.button("UTF-8で開き直す").clicked() {
                    choice = Some(crate::document::Encoding::Utf8);
                }
                if ui.button("Shift_JISで開き直す").clicked() {
                    choice = Some(crate::document::Encoding::ShiftJis);
                }
                if ui.button("キャンセル").clicked() {
                    choice = Some(crate::document::Encoding::Utf8Bom);
                }
            });
        if let Some(encoding) = choice {
            self.encoding_retry = None;
            if encoding != crate::document::Encoding::Utf8Bom {
                match Document::load_with_encoding(&path, encoding) {
                    Ok(doc) => self.add(doc),
                    Err(error) => self.error = format!("読込失敗 {} — {error}", path.display()),
                }
            }
        } else if !open {
            self.encoding_retry = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_event(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    fn frame(editor: &mut Editor, ctx: &Context, events: Vec<Event>) {
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
                ..Default::default()
            },
            |ctx| editor.settings_ui(ctx),
        );
    }

    fn wrapped_rows(shape: &eframe::egui::epaint::Shape, text: &str) -> Option<usize> {
        match shape {
            eframe::egui::epaint::Shape::Text(shape) if shape.galley.text().contains(text) => {
                Some(shape.galley.rows.len())
            }
            eframe::egui::epaint::Shape::Vec(shapes) => {
                shapes.iter().find_map(|shape| wrapped_rows(shape, text))
            }
            _ => None,
        }
    }

    fn editor_with_settings(label: &str) -> (Editor, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "openvivi-settings-ui-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut store = super::super::SettingsStore::at(path.clone());
        store.load().unwrap();
        let editor = Editor {
            settings_store: store,
            settings_draft: Some(super::super::Preferences::default()),
            ..Editor::default()
        };
        (editor, path)
    }

    #[test]
    fn settings_categories_keep_window_bounded_and_do_not_zoom_app() {
        for size in [vec2(1280., 720.), vec2(640., 480.)] {
            let ctx = Context::default();
            let mut editor = Editor {
                settings_draft: Some(super::super::Preferences::default()),
                ..Editor::default()
            };
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            crate::appearance::apply_sizes(&ctx, editor.preferences.ui_size);

            for category in 0..7 {
                editor.settings_category = category;
                let _ = ctx.run(
                    RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ctx| editor.settings_ui(ctx),
                );
                let rect = ctx
                    .memory(|memory| memory.area_rect(Id::new("environment-settings")))
                    .expect("settings window is rendered");
                assert!(
                    rect.width() <= size.x,
                    "size={size:?}, category {category}: {rect:?}"
                );
                assert!(
                    rect.height() <= size.y,
                    "size={size:?}, category {category}: {rect:?}"
                );
                assert_eq!(crate::appearance::ui_size(&ctx), 16.);
            }
        }
    }

    #[test]
    fn long_setting_labels_wrap_inside_narrow_settings_window() {
        let ctx = Context::default();
        let mut editor = Editor {
            settings_category: 1,
            settings_draft: Some(super::super::Preferences::default()),
            ..Editor::default()
        };
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(420., 500.))),
            ..Default::default()
        };
        let mut output = ctx.run(input.clone(), |ctx| editor.settings_ui(ctx));
        for _ in 0..4 {
            output = ctx.run(input.clone(), |ctx| editor.settings_ui(ctx));
        }
        let rows = output
            .shapes
            .iter()
            .find_map(|clipped| wrapped_rows(&clipped.shape, "タイトルに保存文字コードを表示"));
        assert!(
            rows.is_some_and(|rows| rows > 1),
            "label should wrap: {rows:?}"
        );
    }

    #[test]
    fn settings_arrow_keys_change_categories_and_escape_discards_draft() {
        let ctx = Context::default();
        let (mut editor, path) = editor_with_settings("navigation");
        frame(&mut editor, &ctx, vec![key_event(Key::ArrowDown)]);
        assert_eq!(editor.settings_category, 1);
        let original = editor.preferences.clone();
        editor.settings_draft.as_mut().unwrap().ui_size = 24;
        frame(&mut editor, &ctx, vec![key_event(Key::Escape)]);
        assert!(editor.settings_draft.is_none());
        assert_eq!(editor.preferences, original);
        assert!(!path.exists());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn enter_applies_and_closes_settings_when_no_input_is_active() {
        let ctx = Context::default();
        let (mut editor, path) = editor_with_settings("enter-apply");
        editor.settings_draft.as_mut().unwrap().ui_size = 20;
        frame(&mut editor, &ctx, vec![key_event(Key::Enter)]);
        assert!(editor.settings_draft.is_none());
        assert_eq!(editor.preferences.ui_size, 20);
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved.pointer("/appearance/ui_size"), Some(&20.into()));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn restoring_defaults_changes_only_the_draft_until_apply() {
        let (editor, path) = editor_with_settings("draft-defaults");
        let active_preferences = editor.preferences.clone();
        let mut draft = super::super::Preferences {
            ui_size: 24,
            line_numbers: false,
            ..active_preferences.clone()
        };
        reset_settings_draft(&mut draft);
        assert_eq!(draft, super::super::Preferences::default());
        assert_eq!(editor.preferences, active_preferences);
        assert!(!path.exists());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn escape_after_apply_keeps_last_applied_values_and_discards_later_edits() {
        let ctx = Context::default();
        let (mut editor, path) = editor_with_settings("cancel-after-apply");
        let applied = super::super::Preferences {
            ui_size: 20,
            ..super::super::Preferences::default()
        };
        editor.save_and_apply_preferences(&applied).unwrap();
        editor.settings_draft = Some(super::super::Preferences {
            ui_size: 28,
            ..applied.clone()
        });
        frame(&mut editor, &ctx, vec![key_event(Key::Escape)]);
        assert!(editor.settings_draft.is_none());
        assert_eq!(editor.preferences, applied);
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved.pointer("/appearance/ui_size"), Some(&20.into()));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn clearing_history_through_settings_keeps_pins_and_files() {
        let (mut editor, settings_path) = editor_with_settings("clear-history");
        let dir = settings_path.parent().unwrap();
        let file = dir.join("kept.md");
        let recent_path = dir.join("recent-files.json");
        std::fs::write(&file, "document stays").unwrap();
        let mut recent = crate::editor::recent::Recent::load(recent_path.clone()).unwrap();
        recent.touch(&file).unwrap();
        recent.toggle_pin(&file).unwrap();
        editor.recent = recent;

        editor.clear_recent_history().unwrap();
        assert!(editor.recent.files.is_empty());
        assert!(editor.recent.is_pinned(&file));
        assert!(file.exists());
        let saved = crate::editor::recent::Recent::load(recent_path).unwrap();
        assert!(saved.files.is_empty());
        assert!(saved.is_pinned(&file));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
