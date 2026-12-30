use eframe::egui::*;
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    thread,
};

enum Event {
    Line(String),
    Failed(String),
    Exited,
}
#[derive(Default)]
pub(super) struct AgentPane {
    pub(super) open: bool,
    connected: bool,
    status: String,
    pub(super) input: String,
    pub(super) input_focused: bool,
    #[cfg(test)]
    pub(super) input_rect: Option<Rect>,
    output: String,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    rx: Option<mpsc::Receiver<Event>>,
    next_id: u64,
    thread_id: Option<String>,
    busy: bool,
}
impl AgentPane {
    fn connect(&mut self, ctx: &Context) {
        let mut command = codex_app_server_command();
        let mut child = match command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(e) => {
                self.status = format!("Codexを起動できません: {e}");
                return;
            }
        };
        let Some(mut stdin) = child.stdin.take() else {
            self.status = "Codexの入力を開けません".into();
            return;
        };
        let Some(stdout) = child.stdout.take() else {
            self.status = "Codexの出力を開けません".into();
            return;
        };
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(line) => {
                        if tx.send(Event::Line(line)).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Event::Failed(e.to_string()));
                        break;
                    }
                }
            }
            let _ = tx.send(Event::Exited);
        });
        self.next_id = 1;
        let init = serde_json::json!({"jsonrpc":"2.0","id":self.next_id,"method":"initialize","params":{"clientInfo":{"name":"openvivi","title":"OpenViVi","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":false}}});
        if writeln!(stdin, "{init}").is_err() {
            self.status = "Codexへ初期化要求を送れません".into();
            return;
        }
        self.child = Some(child);
        self.stdin = Some(stdin);
        self.rx = Some(rx);
        self.connected = true;
        self.status = "Codexへ接続中".into();
        ctx.request_repaint();
    }
    fn send(&mut self, method: &str, params: serde_json::Value) -> bool {
        if method == "initialized" {
            if let Some(stdin) = &mut self.stdin
                && writeln!(
                    stdin,
                    "{}",
                    serde_json::json!({"jsonrpc":"2.0","method":"initialized","params":{}})
                )
                .is_err()
            {
                self.status = "Codexへの送信に失敗しました".into();
                return false;
            }
            return true;
        }
        self.next_id += 1;
        if let Some(stdin) = &mut self.stdin {
            let msg = serde_json::json!({"jsonrpc":"2.0","id":self.next_id,"method":method,"params":params});
            if writeln!(stdin, "{msg}").is_err() {
                self.status = "Codexへの送信に失敗しました".into();
                return false;
            }
            return true;
        }
        false
    }
    fn start_thread(&mut self, cwd: &str) {
        self.send("thread/start", serde_json::json!({"cwd":cwd,"approvalPolicy":"on-request","sandbox":"workspace-write"}));
    }
    fn submit(&mut self, _cwd: &str) {
        let text = self.input.trim().to_owned();
        if text.is_empty() {
            return;
        }
        if let Some(thread_id) = self.thread_id.clone() {
            if self.send(
                "turn/start",
                serde_json::json!({"threadId":thread_id,"input":[{"type":"text","text":text}]}),
            ) {
                self.output.push_str(&format!("\nあなた: {text}\n"));
                self.input.clear();
                self.busy = true;
                self.status = "応答中".into();
            }
        } else {
            self.status = "接続後に送信できます。入力内容は保持されています".into();
        }
    }
    pub(super) fn show(&mut self, ctx: &Context, path: Option<&std::path::Path>) {
        let events = self
            .rx
            .as_ref()
            .map(|rx| rx.try_iter().collect::<Vec<_>>())
            .unwrap_or_default();
        for event in events {
            match event {
                Event::Line(line) => {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                        if v.get("id").and_then(|v| v.as_u64()) == Some(1)
                            && v.get("result").is_some()
                        {
                            self.send("initialized", serde_json::json!({}));
                            let cwd = path
                                .and_then(|p| p.parent())
                                .unwrap_or(std::path::Path::new("."))
                                .display()
                                .to_string();
                            self.start_thread(&cwd);
                            self.status = "接続済み".into();
                        } else if v.get("id").and_then(|v| v.as_u64()) == Some(2)
                            && v.get("result").is_some()
                        {
                            self.thread_id = v
                                .pointer("/result/thread/id")
                                .and_then(|v| v.as_str())
                                .map(str::to_owned);
                            if self.thread_id.is_none() {
                                self.status = "Codexが会話IDを返しませんでした".into();
                            }
                        } else if v.get("method").and_then(|v| v.as_str()) == Some("thread/started")
                        {
                            self.thread_id = v
                                .pointer("/params/thread/id")
                                .and_then(|v| v.as_str())
                                .map(str::to_owned);
                        } else if v
                            .get("method")
                            .and_then(|v| v.as_str())
                            .is_some_and(|m| m.starts_with("item/agentMessage"))
                        {
                            if let Some(t) = v.pointer("/params/delta").and_then(|v| v.as_str()) {
                                self.output.push_str(t);
                            }
                        } else if v.get("method").and_then(|v| v.as_str()) == Some("turn/completed")
                        {
                            self.busy = false;
                            self.status = "接続済み".into();
                        } else if v.get("error").is_some() {
                            self.status = v
                                .pointer("/error/message")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Codexエラー")
                                .to_owned();
                        }
                    }
                }
                Event::Failed(e) => self.status = format!("通信エラー: {e}"),
                Event::Exited => {
                    self.connected = false;
                    self.status = "Codexが切断しました".into();
                }
            }
        }
        if !self.open {
            if self.input_focused {
                ctx.send_viewport_cmd(ViewportCommand::IMEAllowed(false));
            }
            self.input_focused = false;
            return;
        }
        let narrow = ctx.screen_rect().width() < 800.;
        let mut send_now = false;
        SidePanel::right("codex-agent-pane")
            .default_width(420.)
            .width_range(300.0..=600.0)
            .resizable(true)
            .show_animated(ctx, !narrow, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Codex");
                    ui.label(&self.status);
                    if ui
                        .button(if self.connected { "切断" } else { "接続" })
                        .clicked()
                    {
                        if self.connected {
                            if let Some(mut child) = self.child.take() {
                                let _ = child.kill();
                            }
                            self.stdin.take();
                            self.rx.take();
                            self.connected = false;
                            self.status = "未接続".into();
                        } else {
                            self.connect(ctx);
                        }
                    }
                });
                ui.label(path.map_or_else(
                    || "作業フォルダー: 現在のディレクトリ".into(),
                    |p| format!("作業フォルダー: {}", p.parent().unwrap_or(p).display()),
                ));
                if wslg_needs_ime_setup() {
                    ui.colored_label(
                        Color32::from_rgb(150, 85, 0),
                        "WSLgではUbuntu側のIME（Mozcなど）が必要です",
                    );
                }
                ui.separator();
                let available = ui.available_rect_before_wrap();
                let line_height = ui.text_style_height(&TextStyle::Body);
                let footer_height = (line_height * 4. + ui.spacing().item_spacing.y * 3. + 70.)
                    .min(available.height() * 0.65);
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
                    .show(ui, |ui| ui.label(&self.output));
                ui.scope_builder(UiBuilder::new().max_rect(footer_rect), |ui| {
                    let input_id = Id::new("codex-instruction");
                    if self.input_focused {
                        ui.memory_mut(|memory| memory.request_focus(input_id));
                    }
                    let input_response = ui.add(
                        TextEdit::multiline(&mut self.input)
                            .desired_rows(4)
                            .hint_text("Codexへの指示")
                            .id(input_id),
                    );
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
                    // Keep the platform IME attached to this editor while focused.
                    // TextEdit consumes Enabled/Preedit/Commit before the app routes
                    // keyboard events to Vi or the document editor.
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::IMEAllowed(self.input_focused));
                    if self.input_focused {
                        ui.ctx()
                            .send_viewport_cmd(ViewportCommand::IMEPurpose(IMEPurpose::Normal));
                        ui.ctx()
                            .send_viewport_cmd(ViewportCommand::IMERect(input_response.rect));
                    }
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
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                self.connected && self.thread_id.is_some() && !self.busy,
                                Button::new("送信"),
                            )
                            .clicked()
                        {
                            send_now = true;
                        }
                        if ui.add_enabled(self.busy, Button::new("停止")).clicked()
                            && let Some(id) = &self.thread_id
                        {
                            self.send("turn/interrupt", serde_json::json!({"threadId":id}));
                            self.status = "停止要求中".into();
                        }
                    });
                });
            });
        if send_now {
            let cwd = path
                .and_then(|p| p.parent())
                .unwrap_or(std::path::Path::new("."))
                .display()
                .to_string();
            self.submit(&cwd);
        }
    }
}

fn codex_app_server_command() -> Command {
    #[cfg(windows)]
    {
        // npm installs Codex as codex.cmd on Windows. CreateProcess cannot launch
        // command scripts directly, so route the shim through cmd.exe.
        let mut command = Command::new("cmd.exe");
        command.args([
            "/d",
            "/c",
            "call",
            "codex.cmd",
            "app-server",
            "--listen",
            "stdio://",
        ]);
        command
    }
    #[cfg(not(windows))]
    {
        let mut command = Command::new("codex");
        command.args(["app-server", "--listen", "stdio://"]);
        command
    }
}

fn wslg_needs_ime_setup() -> bool {
    cfg!(target_os = "linux")
        && std::path::Path::new("/mnt/wslg").exists()
        && ["GTK_IM_MODULE", "QT_IM_MODULE", "XMODIFIERS"]
            .iter()
            .all(|name| std::env::var_os(name).is_none())
}

impl Drop for AgentPane {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_is_kept_when_no_thread_is_ready() {
        let mut pane = AgentPane::default();
        pane.input = "指示を保持".into();
        pane.submit(".");
        assert_eq!(pane.input, "指示を保持");
        assert!(pane.output.is_empty());
        assert!(!pane.busy);
    }

    #[test]
    fn whitespace_only_draft_is_not_sent_or_cleared() {
        let mut pane = AgentPane::default();
        pane.input = "  \n  ".into();
        pane.submit(".");
        assert_eq!(pane.input, "  \n  ");
        assert!(pane.output.is_empty());
    }
}
