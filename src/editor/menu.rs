use super::{Editor, toolbar::NAMES};
use eframe::egui::*;
use std::{cell::RefCell, sync::LazyLock};

static MENU_TRACE_ENABLED: LazyLock<bool> =
    LazyLock::new(|| std::env::var("OPENVIVI_MENU_TRACE").as_deref() == Ok("enabled"));
thread_local! { static LAST_MENU_TRACE: RefCell<Vec<(&'static str, String)>> = const { RefCell::new(Vec::new()) }; }

fn trace_menu(ctx: &Context, key: &'static str, state: String) {
    if !*MENU_TRACE_ENABLED {
        return;
    }
    LAST_MENU_TRACE.with_borrow_mut(|last| {
        if let Some((_, previous)) = last.iter_mut().find(|(entry, _)| *entry == key) {
            if *previous == state {
                return;
            }
            *previous = state.clone();
        } else {
            last.push((key, state.clone()));
        }
        {
            eprintln!("[MENU] pass={} {state}", ctx.cumulative_pass_nr());
        }
    });
}

const GROUPS: [(&str, Key, &[usize]); 7] = [
    (
        "ファイル(F)",
        Key::F,
        &[1, 2, 3, 36, 4, 39, 40, 41, 45, 46, 47, 44, 51, 33, 32, 37],
    ),
    (
        "編集(E)",
        Key::E,
        &[8, 9, 5, 6, 7, 38, 25, 26, 10, 11, 12, 28, 29, 30, 31, 27],
    ),
    ("検索(S)", Key::S, &[15, 16, 17, 18, 19, 20, 21, 22, 23]),
    ("表示(V)", Key::V, &[24, 42, 34, 48]),
    ("マクロ(M)", Key::M, &[13, 14]),
    ("設定(O)", Key::O, &[50, 49]),
    ("ヘルプ(H)", Key::H, &[35]),
];
pub fn shortcut(id: usize) -> &'static str {
    match id {
        42 => "Ctrl+Shift+M",
        1 => "Ctrl+N",
        2 => "Ctrl+O",
        3 => "Ctrl+S",
        5 => "Ctrl+X",
        6 => "Ctrl+C",
        7 => "Ctrl+V",
        8 => "Ctrl+Z",
        9 => "Ctrl+Y",
        15 => "Ctrl+F",
        16 => "F3",
        17 => "Shift+F3",
        18 => "Ctrl+H",
        19 => "Ctrl+Shift+F",
        21 => "Shift+F4",
        22 => "F4",
        28 => "Alt+↑",
        29 => "Alt+↓",
        32 => "Ctrl+P",
        36 => "Ctrl+Shift+S",
        37 => "Alt+F4",
        38 => "Ctrl+A",
        39 => "Ctrl+W",
        40 => "Ctrl+Tab",
        41 => "Ctrl+Shift+Tab",
        _ => "",
    }
}
fn label(id: usize) -> &'static str {
    if id == 45 {
        return "最近のファイル ▶";
    }
    if id == 46 {
        return "ピン留めしたファイル ▶";
    }
    if id == 47 {
        return "現在のファイルをピン留め";
    }
    if id == 42 {
        return "Markdownプレビュー";
    }
    if id == 48 {
        return "Codexペイン";
    }
    if id == 44 {
        return "履歴を消去";
    }
    if id == 49 {
        return "カラー設定…";
    }
    if id == 50 {
        return "環境設定…";
    }
    if id == 51 {
        return "文書形式…";
    }
    if id <= 35 {
        NAMES[id - 1]
    } else {
        [
            "別名保存…",
            "終了",
            "すべて選択",
            "タブを閉じる",
            "次のタブ",
            "前のタブ",
        ][id - 36]
    }
}
impl Editor {
    fn menu_items(&self, g: usize) -> Vec<usize> {
        GROUPS[g].2.to_vec()
    }
    fn menu_label(&self, id: usize) -> String {
        if id == 47 && self.checked(47) {
            return "現在のファイルのピン留めを解除".into();
        }
        label(id).into()
    }

    fn shortcuts(&mut self, ctx: &Context) {
        if self.tabs[self.active].markdown.focused {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::M)) {
                self.command(ctx, 42)
            }
            return;
        }
        let c = Modifiers::COMMAND;
        let shift = Modifiers::SHIFT;
        let command = ctx.input_mut(|i| {
            for (id, key, mods) in [
                (42, Key::M, c | shift),
                (19, Key::F, c | shift),
                (36, Key::S, c | shift),
                (9, Key::Z, c | shift),
                (17, Key::F3, shift),
                (21, Key::F4, shift),
                (16, Key::F3, Modifiers::NONE),
                (22, Key::F4, Modifiers::NONE),
                (28, Key::ArrowUp, Modifiers::ALT),
                (29, Key::ArrowDown, Modifiers::ALT),
                (1, Key::N, c),
                (2, Key::O, c),
                (3, Key::S, c),
                (8, Key::Z, c),
                (9, Key::Y, c),
                (15, Key::F, c),
                (18, Key::H, c),
                (32, Key::P, c),
                (38, Key::A, c),
            ] {
                if i.consume_key(mods, key) {
                    return Some(id);
                }
            }
            if let Some(index) = i
                .events
                .iter()
                .position(|e| matches!(e, Event::Cut | Event::Copy))
            {
                return Some(if matches!(i.events.remove(index), Event::Cut) {
                    5
                } else {
                    6
                });
            }
            None
        });
        if let Some(id) = command {
            self.command(ctx, id)
        }
    }
}
#[cfg(test)]
mod tests;

mod render;
