use super::transport::wslg_needs_ime_setup;
use super::*;

impl AgentPane {
    fn render_messages(&self, ui: &mut Ui) {
        let content_width = ui.available_width();
        for message in &self.messages {
            ui.add_space(10.);
            match message.role {
                MessageRole::User => {
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        let max_width = (content_width * 0.88).max(120.);
                        Frame::group(ui.style())
                            .inner_margin(Margin::symmetric(12, 9))
                            .show(ui, |ui| {
                                ui.set_max_width(max_width);
                                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                    ui.small("あなた");
                                    super::super::markdown::render_agent_markdown(
                                        ui,
                                        &message.text,
                                    );
                                });
                            });
                    });
                }
                MessageRole::Assistant => {
                    ui.small("Codex");
                    if message.text.is_empty() && self.turn_state == TurnState::Running {
                        ui.weak("応答を待っています…");
                    } else {
                        super::super::markdown::render_agent_markdown(ui, &message.text);
                    }
                }
                MessageRole::Notice => {
                    ui.weak(&message.text);
                }
            }
            ui.add_space(8.);
        }
    }
    pub(in crate::editor) fn show(&mut self, ctx: &Context, tab: &mut super::super::Tab) {
        let events = self
            .rx
            .as_ref()
            .map(|rx| rx.try_iter().collect::<Vec<_>>())
            .unwrap_or_default();
        for event in events {
            match event {
                Event::Line(line) => self.handle_line(&line),
                Event::Failed(error) => self.protocol_error(
                    "通信／標準出力読取",
                    &format!("Codex App Serverからの応答を読み取れません: {error}"),
                ),
                Event::Exited => {
                    self.preserve_inflight_prompt();
                    self.connected = false;
                    self.pending.clear();
                    self.approvals.clear();
                    if self.turn_state != TurnState::Idle || self.current_turn_id.is_some() {
                        self.turn_state = TurnState::Unknown;
                        self.status = "接続／Codex App Server終了: 実行中ターンの完了通知前にプロセスが終了しました。ターン結果は未確定です。次の操作: 再接続して同じ会話の状態を確認してください。".into();
                        if let Some(thread_id) = self.thread_id.clone() {
                            self.remember_conversation(&thread_id, None);
                        }
                    } else {
                        self.status = "接続／Codex App Server終了: プロセスが終了しました。次の操作: Codex CLIの状態を確認して再接続してください。".into();
                    }
                    if let Some(mut child) = self.child.take() {
                        if child.try_wait().ok().flatten().is_none() {
                            let _ = child.kill();
                        }
                        let _ = child.wait();
                    }
                    self.stdin.take();
                }
            }
        }
        self.load_sessions();
        self.expire_requests();
        if !self.pending.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if !self.open {
            self.input_focused = false;
            self.ime = Default::default();
            self.pending_ime_trigger = None;
            return;
        }
        let requested_cwd = tab
            .doc
            .path()
            .and_then(Path::parent)
            .unwrap_or_else(|| Path::new("."));
        let mut send_now = false;
        let mut restore_failed_prompt = false;
        let mut accept_unknown_turn = false;
        let mut approval_action: Option<(serde_json::Value, String)> = None;
        SidePanel::right("codex-agent-pane")
            .default_width(420.)
            .width_range(300.0..=600.0)
            .resizable(true)
            .show_animated(ctx, ctx.screen_rect().width() >= 800., |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Codex");
                    if ui
                        .button(if self.connected {
                            "切断"
                        } else {
                            "接続／再接続"
                        })
                        .clicked()
                    {
                        if self.connected {
                            let active = self.turn_state != TurnState::Idle;
                            self.confirm_disconnect = active;
                            if !active {
                                self.disconnect(ctx);
                            }
                        } else {
                            self.connect(ctx, requested_cwd);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let close = ui.button("閉じる");
                        #[cfg(test)]
                        {
                            self.close_rect = Some(close.rect);
                        }
                        if close.clicked() {
                            self.close_view();
                        }
                    });
                });
                ui.add(Label::new(&self.status).wrap());
                let shown_cwd = self.thread_cwd.as_deref().unwrap_or(requested_cwd);
                ui.add(
                    Label::new(format!("会話の作業フォルダー: {}", shown_cwd.display()))
                        .truncate(),
                )
                .on_hover_text(shown_cwd.display().to_string());
                if !self.connected {
                    let mut selected_id = self.thread_id.clone();
                    let current_name = self
                        .conversation_name
                        .as_deref()
                        .or_else(|| {
                            self.sessions
                                .as_ref()?
                                .find("codex", self.thread_id.as_deref()?)
                                .map(|entry| entry.name.as_str())
                        })
                        .unwrap_or("会話を選択");
                    ui.horizontal_wrapped(|ui| {
                        ComboBox::from_id_salt("codex-saved-conversations")
                            .selected_text(current_name)
                            .show_ui(ui, |ui| {
                                if let Some(store) = &self.sessions {
                                    for entry in store
                                        .conversations
                                        .iter()
                                        .filter(|entry| entry.provider == "codex")
                                    {
                                        ui.selectable_value(
                                            &mut selected_id,
                                            Some(entry.id.clone()),
                                            format!("{} — {}", entry.name, entry.cwd.display()),
                                        );
                                    }
                                }
                            });
                        if ui.button("新規会話").clicked() {
                            selected_id = None;
                        }
                    });
                    if selected_id != self.thread_id {
                        self.thread_id = selected_id.clone();
                        self.current_turn_id = None;
                        self.turn_state = TurnState::Idle;
                        self.messages.clear();
                        self.conversation_name = None;
                        if let Some(id) = selected_id
                            && let Some(entry) = self
                                .sessions
                                .as_ref()
                                .and_then(|store| store.find("codex", &id))
                        {
                            self.thread_cwd = Some(entry.cwd.clone());
                            self.conversation_name = Some(entry.name.clone());
                            self.current_turn_id = entry.active_turn.clone();
                            if self.current_turn_id.is_some() || entry.turn_uncertain {
                                self.turn_state = TurnState::Unknown;
                            }
                            self.status = "保存済みの会話を選択しました。接続して再開してください".into();
                        } else {
                            self.thread_cwd = Some(session::canonical(requested_cwd));
                            self.status = "新規会話を選択しました。接続して開始してください".into();
                        }
                    }
                }
                if wslg_needs_ime_setup() {
                    ui.colored_label(
                        Color32::from_rgb(150, 85, 0),
                        "WSLgではUbuntu側のIME（Mozcなど）が必要です",
                    );
                }
                ui.separator();
                for approval in &self.approvals {
                    ui.group(|ui| {
                        ui.strong(&approval.title);
                        ui.small(&approval.method);
                        if !approval.detail.is_empty() {
                            ui.label(&approval.detail);
                        }
                        if approval.decisions.is_empty() {
                            ui.label("この承認要求の選択肢に未対応です。接続を維持しても要求には回答しません。");
                        }
                        ui.horizontal_wrapped(|ui| {
                            for (decision, label) in [
                                ("accept", "許可"),
                                ("decline", "拒否"),
                                ("cancel", "キャンセル"),
                            ] {
                                if approval.decisions.iter().any(|item| item == decision)
                                    && ui.button(label).clicked()
                                {
                                    approval_action = Some((approval.id.clone(), decision.into()));
                                }
                            }
                        });
                    });
                }
                if !self.changes.is_empty() {
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            ui.strong("Codexの変更案");
                            if ui.button("選択した差分を適用").clicked() {
                                self.apply_changes_requested = true;
                            }
                        });
                        ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                            for change in &mut self.changes {
                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut change.selected, "");
                                    ui.strong(
                                        change
                                            .path
                                            .file_name()
                                            .unwrap_or_default()
                                            .to_string_lossy()
                                            .to_string(),
                                    );
                                    ui.small(format!("{} / {}", change.kind, change.status));
                                    if ui.small_button("破棄").clicked() {
                                        change.selected = false;
                                        change.status = "利用者が破棄".into();
                                    }
                                });
                                ui.collapsing("差分を表示", |ui| {
                                    ScrollArea::horizontal().show(ui, |ui| {
                                        ui.monospace(&change.diff);
                                    });
                                });
                            }
                        });
                    });
                }
                let available = ui.available_rect_before_wrap();
                let line_height = ui.text_style_height(&TextStyle::Body);
                let footer_height = (line_height * 8. + 56.).min(available.height());
                let footer_rect = Rect::from_min_max(
                    pos2(available.left(), available.bottom() - footer_height),
                    available.max,
                );
                let conversation_height = (footer_rect.top() - ui.cursor().top()).max(0.);
                ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .max_height(conversation_height)
                    .min_scrolled_height(conversation_height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.render_messages(ui));
                ui.scope_builder(UiBuilder::new().max_rect(footer_rect), |ui| {
                    let input_id = Id::new("codex-instruction");
                    if self.input_focused {
                        super::super::ime_trace::log(ctx, format_args!("chat.request_focus"));
                        ui.memory_mut(|memory| memory.request_focus(input_id));
                    }
                    if self.input_focused {
                        ui.input_mut(|input| {
                            let ime_begins_in_frame = input.events.iter().any(|event| {
                                matches!(event, eframe::egui::Event::Ime(ImeEvent::Enabled))
                                    || matches!(event, eframe::egui::Event::Ime(ImeEvent::Preedit(text)) if !text.is_empty())
                            });
                            if ime_begins_in_frame
                                && let Some((trigger, started)) = self.pending_ime_trigger.take()
                                && started.elapsed() <= Duration::from_secs(1)
                                && self.input.ends_with(&trigger)
                                && input.events.iter().any(|e| matches!(e, eframe::egui::Event::Text(s) if s == &trigger))
                            {
                                self.input.truncate(self.input.len() - trigger.len());
                            }
                            let plain_text_event = input.events.iter().rev().find_map(|event| {
                                if let eframe::egui::Event::Text(text) = event {
                                    let mut chars = text.chars();
                                    let is_ascii_letter = chars
                                        .next()
                                        .is_some_and(|ch| ch.is_ascii_alphabetic())
                                        && chars.next().is_none();
                                    is_ascii_letter.then(|| text.clone())
                                } else {
                                    None
                                }
                            });
                            if self.ime.filter(&mut input.events) {
                                input.events.retain(|e| !matches!(e, eframe::egui::Event::Text(_)));
                                self.pending_ime_trigger = None;
                            } else if let Some(text) = plain_text_event {
                                self.pending_ime_trigger = Some((text, Instant::now()));
                            }
                        });
                    } else {
                        self.ime = Default::default();
                        self.pending_ime_trigger = None;
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.attach_current_file, "現在のファイルを添付");
                        ui.checkbox(&mut self.attach_selection, "選択範囲を添付");
                    });
                    let mut attachment_details = Vec::new();
                    if self.attach_current_file {
                        attachment_details.push(format!(
                            "文書 {}{}",
                            tab.doc.path().map_or_else(
                                || "無題".into(),
                                |path| path.display().to_string()
                            ),
                            if tab.doc.dirty() { "（未保存）" } else { "" }
                        ));
                    }
                    if self.attach_selection {
                        attachment_details.push(format!(
                            "選択 byte {}..{}{}",
                            tab.edit.selection.start,
                            tab.edit.selection.end,
                            if tab.doc.dirty() { "（未保存）" } else { "" }
                        ));
                    }
                    if !attachment_details.is_empty() {
                        let details = format!("送信時: {}", attachment_details.join(" / "));
                        ui.add(Label::new(details.clone()).truncate())
                            .on_hover_text(details);
                    }
                    let button_height = ui.spacing().interact_size.y;
                    let input_height = (ui.available_height()
                        - button_height
                        - ui.spacing().item_spacing.y)
                        .max(line_height);
                    let input_width = ui.available_width();
                    let input_response = ui.add(
                        TextEdit::multiline(&mut self.input)
                            .desired_rows(1)
                            .desired_width(input_width)
                            .hint_text("Codexへの指示")
                            .id(input_id)
                            .min_size(vec2(input_width, input_height)),
                    );
                    super::super::ime_trace::log(ctx, format_args!("chat gained={} lost={} changed={}",input_response.gained_focus(),input_response.lost_focus(),input_response.changed()));
                    #[cfg(test)]
                    {
                        self.input_rect = Some(input_response.rect);
                    }
                    if input_response.clicked() {
                        ui.memory_mut(|memory| memory.request_focus(input_response.id));
                    }
                    let clicked_outside = ui.input(|i| {
                        i.pointer.primary_clicked()
                            && i.pointer
                                .interact_pos()
                                .is_some_and(|pos| !input_response.rect.contains(pos))
                    });
                    if clicked_outside {
                        input_response.surrender_focus();
                    }
                    self.input_focused = input_response.has_focus()
                        || input_response.clicked()
                        || self.input_focused && !clicked_outside;
                    if self.input_focused {
                        input_response.request_focus();
                    }
                    // The focused TextEdit supplies the window IME state and caret
                    // rectangle via PlatformOutput, including on return to the body.
                    if self.input_focused
                        && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter))
                    {
                        send_now = true;
                    }
                    if self.input_focused
                        && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
                    {
                        input_response.surrender_focus();
                        self.input_focused = false;
                    }
                    ui.horizontal_wrapped(|ui| {
                        let send = ui.add_enabled(
                            self.can_submit_local_reflection()
                                || (self.connected
                                    && self.thread_id.is_some()
                                    && matches!(
                                        self.turn_state,
                                        TurnState::Idle | TurnState::Unknown
                                    )),
                            Button::new(self.local_action_label().unwrap_or("送信")),
                        );
                        #[cfg(test)]
                        {
                            self.send_rect = Some(send.rect);
                        }
                        if send.clicked() {
                            if self.turn_state == TurnState::Unknown {
                                self.confirm_unknown_turn = true;
                            } else {
                                send_now = true;
                            }
                        }
                        let stop = ui.add_enabled(
                            matches!(self.turn_state, TurnState::Running | TurnState::Approval),
                            Button::new("停止"),
                        );
                        #[cfg(test)]
                        {
                            self.stop_rect = Some(stop.rect);
                        }
                        if stop.clicked() {
                            self.interrupt();
                        }
                        if self.failed_prompt.is_some() && ui.button("失敗した指示を戻す").clicked()
                        {
                            restore_failed_prompt = true;
                        }
                    });
                });
            });
        if let Some((id, decision)) = approval_action {
            self.respond_approval(&id, &decision);
        }
        if restore_failed_prompt {
            if self.input.trim().is_empty() {
                self.input = self.failed_prompt.take().unwrap_or_default();
                self.input_focused = true;
            } else {
                self.status = "ターン送信／指示復元: 入力欄に既存の指示があるため、失敗した指示は別に保持中です。次の操作: 既存入力を送信または退避してから「失敗した指示を戻す」を選んでください。".into();
            }
        }
        if send_now && self.turn_state == TurnState::Unknown {
            self.confirm_unknown_turn = true;
            send_now = false;
        }
        if self.confirm_disconnect {
            Window::new("Codexを切断")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("ターンの結果が未確定になる可能性があります。切断しますか？");
                    ui.horizontal(|ui| {
                        if ui.button("切断").clicked() {
                            self.disconnect(ctx);
                        }
                        if ui.button("キャンセル").clicked() {
                            self.confirm_disconnect = false;
                        }
                    });
                });
        }
        if self.confirm_unknown_turn {
            Window::new("ターン結果を確認できません")
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("前の指示が実行中の可能性があります。新しい指示を送ると作業が重複する場合があります。");
                    ui.horizontal(|ui| {
                        if ui.button("新しい指示を送信").clicked() {
                            accept_unknown_turn = true;
                            self.confirm_unknown_turn = false;
                        }
                        if ui.button("戻る").clicked() {
                            self.confirm_unknown_turn = false;
                        }
                    });
                });
        }
        if accept_unknown_turn {
            self.turn_state = TurnState::Idle;
            self.current_turn_id = None;
            send_now = true;
        }
        if send_now && !self.reflect_prompt(ctx, tab) {
            let mut attachments = Vec::new();
            if self.attach_current_file {
                attachments.push(attachments::Attachment::current_file(
                    tab.doc.path(),
                    &tab.doc.text,
                    tab.doc.dirty(),
                ));
            }
            if self.attach_selection
                && let Some(selection) = attachments::Attachment::selection(
                    tab.doc.path(),
                    &tab.doc.text,
                    tab.edit.selection.clone(),
                    tab.doc.dirty(),
                )
            {
                attachments.push(selection);
            }
            self.send_prompt(&attachments);
        }
    }
}
