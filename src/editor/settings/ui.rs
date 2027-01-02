use super::super::Editor;
use crate::document::Document;
use eframe::egui::*;

fn draw_integer_setting(
    ui: &mut Ui,
    label: &str,
    field: super::IntegerField,
    preferences: &mut super::Preferences,
    numbers: &mut super::IntegerDraft,
    suffix: &str,
) -> Response {
    let had_error = numbers.error(field).is_some();
    let response = ui
        .horizontal(|ui| {
            ui.label(label);
            let response = ui.add(
                TextEdit::singleline(numbers.text_mut(field))
                    .id(Id::new(("settings-integer", field)))
                    .desired_width(64.),
            );
            if !suffix.is_empty() {
                ui.label(suffix);
            }
            response
        })
        .inner;
    if numbers.take_focus(field) {
        response.request_focus();
        response.scroll_to_me(Some(Align::Center));
    }
    let step = if response.has_focus() {
        ui.input_mut(|input| {
            if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                1
            } else if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                -1
            } else {
                0
            }
        })
    } else {
        0
    };
    if step != 0 {
        numbers.step_field(field, step, preferences);
    } else if response.changed() || response.lost_focus() || had_error {
        numbers.sync_valid_field(field, preferences);
    }
    if let Some(error) = numbers.error(field) {
        ui.colored_label(Color32::DARK_RED, error);
    }
    response
}

fn draw_settings_category(
    ui: &mut Ui,
    draft: &mut super::Preferences,
    numbers: &mut super::IntegerDraft,
    category: usize,
) {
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
            draw_integer_setting(
                ui,
                "UI文字サイズ",
                super::IntegerField::UiSize,
                draft,
                numbers,
                " px",
            );
            draw_integer_setting(
                ui,
                "本文文字サイズ",
                super::IntegerField::EditorSize,
                draft,
                numbers,
                " px",
            );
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
            draw_integer_setting(
                ui,
                "タブ表示幅",
                super::IntegerField::TabWidth,
                draft,
                numbers,
                "",
            );
            draw_integer_setting(
                ui,
                "整形インデント幅",
                super::IntegerField::IndentWidth,
                draft,
                numbers,
                "",
            );
            draw_integer_setting(
                ui,
                "揃え幅",
                super::IntegerField::AlignmentWidth,
                draft,
                numbers,
                " 桁",
            );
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
        let mut numbers = self
            .settings_integer_draft
            .clone()
            .unwrap_or_else(|| super::IntegerDraft::from_preferences(&draft));
        ctx.memory_mut(|memory| {
            memory.set_modal_layer(LayerId::new(Order::Middle, Id::new("environment-settings")));
        });
        if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            self.settings_draft = None;
            self.settings_integer_draft = None;
            self.settings_recovery_confirm = false;
            self.settings_history_confirm = false;
            return;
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
                                    draw_settings_category(
                                        ui,
                                        &mut draft,
                                        &mut numbers,
                                        self.settings_category,
                                    );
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
                        numbers.reset(&draft);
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
        // Let focused controls (such as integer text fields) handle arrow keys first.
        // Unconsumed arrows navigate settings categories after the window has
        // had a chance to update keyboard focus for this frame.
        if !ctx.wants_keyboard_input() {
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
        }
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
                    draft = preferences;
                    numbers.reset(&draft);
                    self.settings_draft = Some(draft.clone());
                    self.error = self.settings_store.warnings().join("; ");
                }
                Err(error) => self.error = error.to_string(),
            }
        }
        if apply {
            if let Some(first_invalid) = numbers.validate_all(&mut draft) {
                self.settings_category = first_invalid.category();
                close = false;
            } else {
                match self.save_and_apply_preferences(&draft) {
                    Ok(()) => {
                        numbers.normalize_from_preferences(&draft);
                        self.settings_draft = Some(draft);
                        self.error.clear();
                    }
                    Err(error) => {
                        self.error = format!("設定保存失敗 — {error}");
                        close = false;
                    }
                }
            }
        }
        self.settings_integer_draft = Some(numbers.clone());
        if !open || close {
            self.settings_draft = None;
            self.settings_integer_draft = None;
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
                    self.settings_integer_draft = Some(super::IntegerDraft::from_preferences(
                        self.settings_draft.as_ref().unwrap(),
                    ));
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

    fn numeric_probe_frame(
        ctx: &Context,
        preferences: &mut super::super::Preferences,
        numbers: &mut super::super::IntegerDraft,
        events: Vec<Event>,
    ) -> (Rect, bool, bool) {
        let mut rect = Rect::NOTHING;
        let mut field_has_focus = false;
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let response = draw_integer_setting(
                        ui,
                        "UI文字サイズ",
                        super::super::IntegerField::UiSize,
                        preferences,
                        numbers,
                        " px",
                    );
                    rect = response.rect;
                    field_has_focus = response.has_focus();
                });
            },
        );
        let wants_keyboard_input = ctx.wants_keyboard_input();
        (rect, field_has_focus, wants_keyboard_input)
    }

    #[test]
    fn invalid_integer_text_is_kept_explained_and_focusable() {
        for input_text in ["99", "", "18.5", "abc"] {
            let ctx = Context::default();
            let mut preferences = super::super::Preferences::default();
            let mut numbers = super::super::IntegerDraft::from_preferences(&preferences);
            *numbers.text_mut(super::super::IntegerField::UiSize) = input_text.to_owned();
            let (rect, _, _) = numeric_probe_frame(&ctx, &mut preferences, &mut numbers, vec![]);
            let pointer = rect.center();
            let pointer_events = |pressed| {
                vec![
                    Event::PointerMoved(pointer),
                    Event::PointerButton {
                        pos: pointer,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]
            };
            numeric_probe_frame(&ctx, &mut preferences, &mut numbers, pointer_events(true));
            let (_, focused_after_click, wants_input_after_click) =
                numeric_probe_frame(&ctx, &mut preferences, &mut numbers, pointer_events(false));
            let (_, focused_after_tab, wants_input_after_tab) = numeric_probe_frame(
                &ctx,
                &mut preferences,
                &mut numbers,
                vec![key_event(Key::Tab)],
            );
            println!(
                "input={input_text:?}, committed_value={}, error={:?}, focused_after_click={focused_after_click}, wants_input_after_click={wants_input_after_click}, focused_after_tab={focused_after_tab}, wants_input_after_tab={wants_input_after_tab}",
                preferences.ui_size,
                numbers.error(super::super::IntegerField::UiSize)
            );
            assert_eq!(
                preferences.ui_size, 16,
                "invalid integer input {input_text:?} must not be rounded or replace the draft value"
            );
            assert_eq!(numbers.text(super::super::IntegerField::UiSize), input_text);
            assert!(numbers.error(super::super::IntegerField::UiSize).is_some());
            assert!(
                numbers
                    .validate_all(&mut preferences)
                    .is_some_and(|field| field == super::super::IntegerField::UiSize)
            );
            let (_, focused_after_validation, wants_input_after_validation) =
                numeric_probe_frame(&ctx, &mut preferences, &mut numbers, vec![]);
            println!(
                "input={input_text:?}, focused_after_validation={focused_after_validation}, wants_input_after_validation={wants_input_after_validation}"
            );
            assert!(focused_after_validation);
        }
    }

    #[test]
    fn focused_integer_field_arrow_up_increments_without_clamping() {
        let ctx = Context::default();
        let mut preferences = super::super::Preferences::default();
        let mut numbers = super::super::IntegerDraft::from_preferences(&preferences);
        let (rect, _, _) = numeric_probe_frame(&ctx, &mut preferences, &mut numbers, vec![]);
        let pointer = rect.center();
        let pointer_events = |pressed| {
            vec![
                Event::PointerMoved(pointer),
                Event::PointerButton {
                    pos: pointer,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]
        };
        numeric_probe_frame(&ctx, &mut preferences, &mut numbers, pointer_events(true));
        numeric_probe_frame(&ctx, &mut preferences, &mut numbers, pointer_events(false));
        numeric_probe_frame(
            &ctx,
            &mut preferences,
            &mut numbers,
            vec![key_event(Key::ArrowUp)],
        );
        assert_eq!(preferences.ui_size, 17);
        assert_eq!(numbers.text(super::super::IntegerField::UiSize), "17");
        assert!(numbers.error(super::super::IntegerField::UiSize).is_none());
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
    fn settings_dialog_owns_a_modal_layer() {
        let ctx = Context::default();
        let mut editor = Editor {
            settings_draft: Some(super::super::Preferences::default()),
            ..Editor::default()
        };
        frame(&mut editor, &ctx, vec![]);
        let expected = LayerId::new(Order::Middle, Id::new("environment-settings"));
        assert_eq!(
            ctx.memory(|memory| memory.top_modal_layer()),
            Some(expected)
        );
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
    fn invalid_integer_prevents_apply_and_focuses_first_invalid_field() {
        let ctx = Context::default();
        let (mut editor, path) = editor_with_settings("invalid-integer-apply");
        let applied = editor.preferences.clone();
        let mut numbers = super::super::IntegerDraft::from_preferences(&applied);
        *numbers.text_mut(super::super::IntegerField::UiSize) = "99".into();
        *numbers.text_mut(super::super::IntegerField::EditorSize) = "".into();
        editor.settings_integer_draft = Some(numbers);

        frame(&mut editor, &ctx, vec![key_event(Key::Enter)]);
        assert!(editor.settings_draft.is_some());
        assert_eq!(editor.preferences, applied);
        assert!(!path.exists(), "invalid values must not be saved");
        assert_eq!(editor.settings_category, 1);
        let numbers = editor.settings_integer_draft.as_ref().unwrap();
        assert!(numbers.error(super::super::IntegerField::UiSize).is_some());
        assert!(
            numbers
                .error(super::super::IntegerField::EditorSize)
                .is_some()
        );

        frame(&mut editor, &ctx, vec![]);
        assert!(ctx.memory(|memory| memory.has_focus(Id::new((
            "settings-integer",
            super::super::IntegerField::UiSize
        )))));
        assert!(!ctx.memory(|memory| memory.has_focus(Id::new((
            "settings-integer",
            super::super::IntegerField::EditorSize
        )))));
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
