use super::{Editor, toolbar::NAMES};
use eframe::egui::*;
const GROUPS: [(&str, Key, &[usize]); 6] = [
    (
        "ファイル(F)",
        Key::F,
        &[1, 2, 3, 36, 4, 39, 40, 41, 45, 46, 47, 33, 32, 37],
    ),
    (
        "編集(E)",
        Key::E,
        &[8, 9, 5, 6, 7, 38, 25, 26, 10, 11, 12, 28, 29, 30, 31, 27],
    ),
    ("検索(S)", Key::S, &[15, 16, 17, 18, 19, 20, 21, 22, 23]),
    ("表示(V)", Key::V, &[24, 42, 34, 48]),
    ("マクロ(M)", Key::M, &[13, 14]),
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
    pub(super) fn menu_bar(&mut self, ctx: &Context) {
        let disabled = self.dialog.is_some()
            || self.tools.window.is_some()
            || self.tools.play.is_some()
            || self.vi.active();
        if disabled {
            self.tools.menu = None;
            self.tools.file_list = None;
        }
        let navigation =
            ctx.input(|i| i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp));
        let mut command = None;
        let mut opening = false;
        let mut parent_outside = false;
        self.tools.block = self.tools.menu.is_some();
        if !disabled {
            for (n, (_, key, _)) in GROUPS.iter().enumerate() {
                if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, *key))
                    || n == 0 && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F10))
                {
                    self.tools.file_list = None;
                    self.tools.menu = Some(n);
                    self.tools.highlight = 0;
                    opening = true;
                }
            }
            if let Some(g) = self.tools.menu {
                if self.tools.file_list.is_some() {
                    command = self.file_list_keys(ctx);
                } else {
                    let keys = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
                    let items = self.menu_items(g);
                    if keys(Key::Escape) {
                        self.tools.menu = None
                    } else if matches!(items[self.tools.highlight], 45 | 46)
                        && keys(Key::ArrowRight)
                    {
                        let list = if items[self.tools.highlight] == 45 {
                            super::file_menu::FileList::Recent
                        } else {
                            super::file_menu::FileList::Pinned
                        };
                        self.open_file_list(list, self.tools.file_list_anchor);
                        opening = true;
                    } else if keys(Key::ArrowRight) {
                        self.tools.menu = Some((g + 1) % 6);
                        self.tools.highlight = 0
                    } else if keys(Key::ArrowLeft) {
                        self.tools.menu = Some((g + 5) % 6);
                        self.tools.highlight = 0
                    } else if keys(Key::Enter) {
                        command = Some(items[self.tools.highlight])
                    } else {
                        let up = keys(Key::ArrowUp);
                        if up || keys(Key::ArrowDown) {
                            for _ in &items {
                                self.tools.highlight = (self.tools.highlight
                                    + if up { items.len() - 1 } else { 1 })
                                    % items.len();
                                if self.enabled(items[self.tools.highlight]) {
                                    break;
                                }
                            }
                        }
                    }
                }
                self.tools.block = true;
            } else if !self.agent.input_focused {
                self.shortcuts(ctx)
            }
        }
        TopBottomPanel::top("menus")
            .exact_height(crate::appearance::row_height(ctx).max(32.))
            .frame(Frame::NONE.fill(Color32::from_gray(245)))
            .show(ctx, |ui| {
                if disabled {
                    ui.disable()
                }
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.;
                    let mut count = 0;
                    for (n, (name, _, _)) in GROUPS.iter().enumerate() {
                        if ui.available_width() < 120. {
                            break;
                        }
                        let r = ui.selectable_label(self.tools.menu == Some(n), *name);
                        if r.clicked() {
                            self.tools.file_list = None;
                            self.tools.menu = if self.tools.menu == Some(n) {
                                None
                            } else {
                                Some(n)
                            };
                            self.tools.highlight = 0;
                            opening = true
                        }
                        if self.tools.menu == Some(n) {
                            self.tools.anchor = r.rect.left_bottom()
                        }
                        count += 1;
                    }
                    if count < 6 {
                        let r = ui.menu_button("»", |ui| {
                            for (i, (name, _, _)) in GROUPS.iter().enumerate().skip(count) {
                                if ui.button(*name).clicked() {
                                    self.tools.menu = Some(i);
                                    self.tools.highlight = 0;
                                    opening = true;
                                    ui.close_menu();
                                }
                            }
                        });
                        if self.tools.menu.is_some_and(|n| n >= count) {
                            self.tools.anchor = r.response.rect.left_bottom()
                        }
                    }
                });
            });
        if let Some(g) = self.tools.menu {
            self.tools.block = true;
            let items = self.menu_items(g);
            if !self.enabled(items[self.tools.highlight])
                && let Some(n) = items.iter().position(|&id| self.enabled(id))
            {
                self.tools.highlight = n
            }
            let response = Area::new(Id::new("commands"))
                .order(Order::Foreground)
                .fixed_pos(self.tools.anchor)
                .default_size(vec2(350., (ctx.screen_rect().height() - 55.).min(760.)))
                .show(ctx, |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        let ui_font = FontId::proportional(crate::appearance::ui_size(ctx));
                        let width = items
                            .iter()
                            .map(|&id| {
                                ui.fonts(|f| {
                                    let font = ui_font.clone();
                                    f.layout_no_wrap(
                                        format!("✓  {}", self.menu_label(id)),
                                        font.clone(),
                                        Color32::BLACK,
                                    )
                                    .size()
                                    .x + f
                                        .layout_no_wrap(shortcut(id).into(), font, Color32::BLACK)
                                        .size()
                                        .x
                                        + 60.
                                })
                            })
                            .fold(322_f32, f32::max)
                            .min((ctx.screen_rect().width() - 40.).max(200.));
                        ui.set_min_width(width);
                        ScrollArea::vertical()
                            .max_height((ctx.screen_rect().height() - 55.).min(760.))
                            .show(ui, |ui| {
                                for (n, &id) in items.iter().enumerate() {
                                    let title = if id == 13 && self.tools.recording {
                                        "記録停止"
                                    } else {
                                        &self.menu_label(id)
                                    };
                                    let text = format!(
                                        "{}  {}",
                                        if self.checked(id) { "✓" } else { "  " },
                                        title
                                    );
                                    let r = ui.add_enabled(
                                        self.enabled(id),
                                        Button::new(text)
                                            .truncate()
                                            .shortcut_text(shortcut(id))
                                            .selected(n == self.tools.highlight)
                                            .min_size(vec2(
                                                width,
                                                crate::appearance::row_height(ctx),
                                            )),
                                    );
                                    if matches!(id, 45 | 46) && n == self.tools.highlight {
                                        self.tools.file_list_anchor = r.rect.right_top();
                                    }
                                    if n == self.tools.highlight && navigation {
                                        r.scroll_to_me(None)
                                    }
                                    if id >= 100 {
                                        r.clone().on_hover_text(
                                            self.recent.files[id - 100].display().to_string(),
                                        );
                                    }
                                    if r.clicked() {
                                        if matches!(id, 45 | 46) {
                                            self.tools.highlight = n;
                                            self.tools.file_list_anchor = r.rect.right_top();
                                        }
                                        command = Some(id)
                                    }
                                    r.on_disabled_hover_text(
                                        "現在のモード・選択範囲または履歴では実行できません",
                                    );
                                }
                            });
                    });
                });
            if !opening && response.response.clicked_elsewhere() {
                parent_outside = true;
            }
        }
        if let Some(id @ (45 | 46)) = command {
            let list = if id == 45 {
                super::file_menu::FileList::Recent
            } else {
                super::file_menu::FileList::Pinned
            };
            self.open_file_list(list, self.tools.file_list_anchor);
            command = None;
            opening = true;
        }
        if self.tools.menu != Some(0) {
            self.tools.file_list = None;
        }
        let (child_command, child_contains) = self.file_list_popup(ctx);
        if let Some(id) = child_command {
            command = Some(id)
        }
        if parent_outside && !child_contains && !opening {
            self.tools.menu = None;
            self.tools.file_list = None;
        }
        if let Some(id) = command {
            self.tools.menu = None;
            self.tools.file_list = None;
            self.command(ctx, id)
        }
    }
}
#[test]
fn menus_cover_every_command() {
    let mut ids = GROUPS
        .iter()
        .flat_map(|g| g.2.iter().copied())
        .collect::<Vec<_>>();
    ids.sort();
    assert_eq!(ids, (1..=42).chain([45, 46, 47, 48]).collect::<Vec<_>>());
}
