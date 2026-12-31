use super::{AgentPane, MessageRole, TurnState};
use crate::editor::{Tab, edit::byte};
use eframe::egui::{Context, Id, TextEdit};
use serde_json::Value;

pub(super) struct Answer {
    pub(super) thread: String,
    pub(super) turn: String,
    item: String,
    text: String,
    pub(super) completed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Insert,
    Append,
    Replace,
}

// A local request never goes through the app-server queue. Consume it by
// value so a repeated notification cannot replay a document edit.
struct Request {
    id: u64,
    tab_id: u64,
    version: crate::editor::edit::Snapshot,
    turn: String,
    item: String,
    action: Action,
}

// Only a complete, standalone instruction can authorize an edit. Never scan
// replies, quoted documents or a substring of a longer prompt for commands.
fn parse(prompt: &str) -> Option<Action> {
    let prompt = prompt.trim().trim_end_matches(['。', '！', '!']);
    let prompt = prompt.strip_suffix("ください").unwrap_or(prompt);
    let command = [
        "先ほどの漢字変換の10行を",
        "先ほどの内容を",
        "先ほどの回答を",
        "上記の内容を",
        "上記内容を",
        "上記を",
        "直前の回答を",
        "この回答を",
        "回答を",
    ]
    .into_iter()
    .find_map(|prefix| prompt.strip_prefix(prefix))
    .unwrap_or(prompt);
    let command = ["エディタ欄に", "エディタに", "本文に", "エディターに"]
        .into_iter()
        .find_map(|prefix| command.strip_prefix(prefix))
        .unwrap_or(command);
    match command {
        "貼り付けて"
        | "貼り付け"
        | "貼って"
        | "挿入して"
        | "挿入"
        | "カーソル位置に挿入して"
        | "反映して"
        | "反映" => Some(Action::Insert),
        "文末に追加して" | "文末に追加" | "文末に追記して" | "末尾に追加して" => {
            Some(Action::Append)
        }
        "選択範囲を置き換えて"
        | "選択範囲を置換して"
        | "選択範囲を置換"
        | "選択範囲を上記内容で置き換えて" => Some(Action::Replace),
        _ => None,
    }
}

impl AgentPane {
    pub(super) fn local_action_label(&self) -> Option<&'static str> {
        match parse(&self.input)? {
            Action::Insert => Some("本文に挿入"),
            Action::Append => Some("文末に追加"),
            Action::Replace => Some("選択範囲を置換"),
        }
    }

    pub(super) fn track_answer(&mut self, value: &Value, method: &str) {
        let params = &value["params"];
        let (Some(thread), Some(turn)) =
            (self.thread_id.as_deref(), self.current_turn_id.as_deref())
        else {
            return;
        };
        if params["threadId"].as_str().is_some_and(|id| id != thread)
            || params["turnId"].as_str() != Some(turn)
        {
            return;
        }
        let item = &params["item"];
        let finished = method == "item/completed";
        if finished && item["type"] != "agentMessage" {
            return;
        }
        let Some(id) = (if finished {
            &item["id"]
        } else {
            &params["itemId"]
        })
        .as_str() else {
            return;
        };
        if self
            .answer
            .as_ref()
            .is_none_or(|a| a.thread != thread || a.turn != turn || a.item != id)
        {
            self.answer = Some(Answer {
                thread: thread.into(),
                turn: turn.into(),
                item: id.into(),
                text: String::new(),
                completed: false,
            });
        }
        let answer = self.answer.as_mut().unwrap();
        if finished {
            if item["phase"] == "commentary" {
                self.answer = None;
            } else if let Some(text) = item["text"].as_str() {
                answer.text = text.to_owned();
            }
        } else if let Some(delta) = params["delta"].as_str() {
            answer.text.push_str(delta);
        }
    }

    pub(super) fn reflect_prompt(&mut self, ctx: &Context, tab: &mut Tab) -> bool {
        let Some(action) = parse(&self.input) else {
            return false;
        };
        if !self.connected || self.turn_state != TurnState::Idle || self.current_turn_id.is_some() {
            self.status = "本文反映には接続中の会話と完了済みの回答が必要です。".into();
            return true;
        }
        let Some(answer) = self.answer.as_ref().filter(|a| {
            a.completed
                && Some(a.thread.as_str()) == self.thread_id.as_deref()
                && !a.text.trim().is_empty()
        }) else {
            self.status = "反映できる回答がありません。この会話で回答を取得してください。".into();
            return true;
        };
        self.next_id += 1;
        let request = Request {
            id: self.next_id,
            tab_id: tab.id,
            version: tab.snapshot(),
            turn: answer.turn.clone(),
            item: answer.item.clone(),
            action,
        };
        self.apply_request(ctx, tab, request);
        true
    }

    fn apply_request(&mut self, ctx: &Context, tab: &mut Tab, request: Request) {
        let Some(answer) = self.answer.as_ref().filter(|a| {
            a.completed
                && a.item == request.item
                && a.turn == request.turn
                && self.thread_id.as_ref() == Some(&a.thread)
        }) else {
            self.status = "対象の回答が変わりました。会話を確認してください。".into();
            return;
        };
        if request.id != self.next_id
            || !self.connected
            || self.turn_state != TurnState::Idle
            || request.tab_id != tab.id
            || request.version.0 != tab.doc.text
            || request.version.1 != tab.edit.selection
            || parse(&self.input) != Some(request.action)
        {
            self.status =
                "本文反映を中止しました。接続と対象文書、選択位置を確認してください。".into();
            return;
        }
        match apply(ctx, tab, request.action, &answer.text, request.version.0) {
            Ok(result) => {
                let prompt = std::mem::take(&mut self.input);
                self.add_message(MessageRole::User, prompt);
                self.status = format!("{} に{}", tab.description(), result);
                self.add_message(MessageRole::Notice, self.status.clone());
                self.pending_ime_trigger = None;
                self.input_focused = true;
                ctx.memory_mut(|m| m.request_focus(Id::new("codex-instruction")));
            }
            Err(reason) => self.status = reason.into(),
        }
    }
}

fn apply(
    ctx: &Context,
    tab: &mut Tab,
    action: Action,
    answer: &str,
    mut text: String,
) -> Result<&'static str, &'static str> {
    if tab.locked() {
        return Err("読み取り専用または表モードです。解除してから再送してください。");
    }
    let selection = tab.edit.selection.clone();
    if tab.doc.text.get(selection.clone()).is_none() {
        return Err("本文の位置が変わりました。挿入位置を指定し直してください。");
    }
    let (range, result) = match action {
        Action::Insert => {
            let at = TextEdit::load_state(ctx, Id::new(("doc", tab.id)))
                .and_then(|s| s.cursor.char_range())
                .map(|r| byte(&tab.doc.text, r.primary.index))
                .filter(|&at| at == selection.start || at == selection.end)
                .unwrap_or(selection.end);
            (at..at, "回答を挿入しました")
        }
        Action::Append => {
            let end = tab.doc.text.len();
            (end..end, "回答を文末に追加しました")
        }
        Action::Replace => {
            if selection.is_empty() || tab.edit.rect {
                return Err("置換する本文を通常の範囲選択で指定してから再送してください。");
            }
            (selection, "回答で選択範囲を置換しました")
        }
    };
    let end = range.start + answer.len();
    text.replace_range(range, answer);
    if text == tab.doc.text {
        return Err("選択内容と回答が同じため変更はありません。");
    }
    // Keep this edit separate from the Vi insert session on either side.
    let inserting = tab.insertion.take();
    let resume = inserting.is_some();
    if let Some((old, len)) = inserting {
        tab.edit.undo.truncate(len);
        tab.remember(old);
    }
    tab.change(ctx, text, end..end);
    if resume {
        tab.insertion = Some((tab.snapshot(), tab.edit.undo.len()));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Editor;
    use eframe::egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, vec2};
    use serde_json::json;

    fn ready(text: &str, status: &str) -> AgentPane {
        let mut pane = AgentPane::default();
        pane.open = true;
        pane.connected = true;
        pane.thread_id = Some("thread".into());
        pane.current_turn_id = Some("turn".into());
        pane.turn_state = TurnState::Running;
        for (item, delta) in [("first", "作業中です"), ("final", text)] {
            pane.handle_line(
                &json!({"method":"item/agentMessage/delta","params":{
                    "threadId":"thread","turnId":"turn","itemId":item,"delta":delta
                }})
                .to_string(),
            );
        }
        pane.handle_line(
            &json!({"method":"item/completed","params":{"threadId":"thread","turnId":"turn",
            "item":{"id":"final","type":"agentMessage","text":text}}})
            .to_string(),
        );
        pane.handle_line(&json!({"method":"turn/completed","params":{"threadId":"thread","turn":{"id":"turn","status":status}}}).to_string());
        pane
    }

    #[test]
    fn reflect_ctrl_enter_inserts_once_and_undo_restores_document() {
        let answer = (1..=10)
            .map(|n| format!("{n}. 確認"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut e = Editor {
            agent: ready(&answer, "completed"),
            ..Default::default()
        };
        let ctx = Context::default();
        e.tabs[0].doc.text = "前後".into();
        let frame = |e: &mut Editor, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100., 760.))),
                    events,
                    ..Default::default()
                },
                |ctx| e.draw(ctx),
            );
        };
        frame(&mut e, vec![]);
        e.tabs[0].select(&ctx, 3..3);
        e.agent.input_focused = true;
        e.agent.input = "上記内容をエディタ欄に貼り付けて".into();
        frame(&mut e, vec![]);
        frame(
            &mut e,
            vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::CTRL,
            }],
        );
        frame(&mut e, vec![]);
        assert_eq!(
            e.tabs[0].doc.text,
            format!("前{answer}後"),
            "{}",
            e.agent.status
        );
        assert!(e.agent.input.is_empty() && e.agent.pending.is_empty());
        assert!(e.tabs[0].doc.path().is_none() && e.tabs[0].doc.dirty());
        assert_eq!(e.tabs[0].edit.undo.len(), 1);
        let press = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        frame(&mut e, vec![press(Key::Escape, Modifiers::NONE)]);
        frame(&mut e, vec![press(Key::Z, Modifiers::COMMAND)]);
        assert_eq!(e.tabs[0].doc.text, "前後");
        assert_eq!(e.tabs[0].edit.selection, 3..3);
    }

    #[test]
    fn reflect_append_insert_and_replace_keep_selection_safe() {
        let ctx = Context::default();
        let mut tab = Tab::default();
        tab.doc.text = "前中後".into();
        tab.select(&ctx, 3..6);
        let mut pane = ready("答", "completed");
        for (command, expected) in [
            ("文末に追加して", "前中後答"),
            ("本文に貼り付けて", "前中答後"),
            ("選択範囲を置き換えて", "前答後"),
        ] {
            pane.input = command.into();
            assert!(pane.reflect_prompt(&ctx, &mut tab));
            assert_eq!(tab.doc.text, expected);
            assert!(!pane.reflect_prompt(&ctx, &mut tab));
            tab.history(&ctx, false);
            assert_eq!(tab.doc.text, "前中後");
        }
    }

    #[test]
    fn reflect_rechecks_target_before_applying() {
        let ctx = Context::default();
        let mut pane = ready("追加", "completed");
        let mut tab = Tab::default();
        tab.doc.text = "前後".into();
        pane.input = "文末に追加して".into();
        for changed in [
            "id",
            "tab",
            "text",
            "selection",
            "answer",
            "cancel",
            "disconnect",
        ] {
            let mut request = Request {
                id: pane.next_id,
                tab_id: tab.id,
                version: tab.snapshot(),
                turn: "turn".into(),
                item: "final".into(),
                action: Action::Append,
            };
            match changed {
                "id" => request.id += 1,
                "tab" => request.tab_id += 1,
                "text" => request.version.0.clear(),
                "selection" => request.version.1 = 3..3,
                "answer" => request.item = "first".into(),
                "cancel" => pane.input.clear(),
                _ => pane.connected = false,
            }
            pane.apply_request(&ctx, &mut tab, request);
            assert_eq!(tab.doc.text, "前後", "{changed}");
            assert!(tab.edit.undo.is_empty());
            pane.input = "文末に追加して".into();
        }
    }

    #[test]
    fn reflect_denies_invalid_sources_and_targets() {
        let ctx = Context::default();
        let mut tab = Tab::default();
        for reason in [
            "interrupted",
            "failed",
            "readonly",
            "table",
            "empty",
            "thread",
            "disconnect",
            "running",
        ] {
            let mut pane = ready(
                "答",
                if matches!(reason, "interrupted" | "failed") {
                    reason
                } else {
                    "completed"
                },
            );
            tab.edit.readonly = reason == "readonly";
            tab.edit.table = reason == "table";
            if reason == "thread" {
                pane.thread_id = Some("other".into());
            }
            if reason == "disconnect" {
                pane.connected = false;
            }
            if reason == "running" {
                pane.turn_state = TurnState::Running;
            }
            pane.input = if reason == "empty" {
                "選択範囲を置換"
            } else {
                "文末に追加して"
            }
            .into();
            assert!(pane.reflect_prompt(&ctx, &mut tab));
            assert!(
                !pane.input.is_empty() && tab.doc.text.is_empty() && tab.edit.undo.is_empty(),
                "{reason}"
            );
        }
        for prompt in [
            "「本文に貼り付けて」",
            "文末に追加してよいですか？",
            "上記を本文に貼り付けて\n保存して",
            "この文章を要約して",
        ] {
            assert_eq!(parse(prompt), None);
        }
    }
}
