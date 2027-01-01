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
    pub(super) fn menu_bar(&mut self, ctx: &Context) {
        let dialog_active = self.dialog.is_some();
        let modal_active = self.tools.window.is_some();
        let playback_active = self.tools.play.is_some();
        let vi_command_active = self.vi.active();
        let disabled = dialog_active || modal_active || playback_active || vi_command_active;
        if disabled {
            if self.tools.menu.is_some() {
                trace_menu(
                    ctx,
                    "close",
                    format!(
                        "reason=blocked menu={:?} dialog={dialog_active} modal={modal_active} macro_playback={playback_active} vi_command={vi_command_active}",
                        self.tools.menu,
                    ),
                );
            }
            self.tools.menu = None;
            self.tools.file_list = None;
        }
        let navigation =
            ctx.input(|i| i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp));
        let mut command = None;
        let mut opening = false;
        let mut parent_outside = false;
        let mut open_source = None;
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
                    open_source = Some("keyboard");
                }
            }
            if let Some(g) = self.tools.menu {
                if self.tools.file_list.is_some() {
                    command = self.file_list_keys(ctx);
                } else {
                    let keys = |k| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
                    let items = self.menu_items(g);
                    if keys(Key::Escape) {
                        trace_menu(
                            ctx,
                            "close",
                            format!("reason=escape menu={g} child_open=false"),
                        );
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
                        self.tools.menu = Some((g + 1) % GROUPS.len());
                        self.tools.highlight = 0
                    } else if keys(Key::ArrowLeft) {
                        self.tools.menu = Some((g + GROUPS.len() - 1) % GROUPS.len());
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
        let mut visible_menus = 0;
        let mut menu_width = 0.;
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
                    menu_width = ui.available_width();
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
                            opening = true;
                            open_source = Some("menu-click");
                        }
                        if self.tools.menu == Some(n) {
                            self.tools.anchor = r.rect.left_bottom()
                        }
                        count += 1;
                    }
                    visible_menus = count;
                    if count < GROUPS.len() {
                        let r = ui.menu_button("»", |ui| {
                            for (i, (name, _, _)) in GROUPS.iter().enumerate().skip(count) {
                                if ui.button(*name).clicked() {
                                    self.tools.menu = Some(i);
                                    self.tools.highlight = 0;
                                    opening = true;
                                    open_source = Some("overflow-menu");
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
            let mut scroll_metrics = None;
            // Each menu has different content height. Keep egui's remembered
            // Area size independent so a short menu cannot clip a later one.
            let response = Area::new(Id::new(("commands", g)))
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
                        let scroll = ScrollArea::vertical()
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
                                    r.on_disabled_hover_text(if id == 49 {
                                        "カラー設定画面は未実装です"
                                    } else {
                                        "現在のモード・選択範囲または履歴では実行できません"
                                    });
                                }
                            });
                        scroll_metrics =
                            Some((scroll.inner_rect, scroll.content_size, scroll.state.offset));
                    });
                });
            if let Some((viewport, content, offset)) = scroll_metrics {
                trace_menu(
                    ctx,
                    "popup",
                    format!(
                        "popup menu={g} items={} highlight={} screen={:?} anchor={:?} popup={:?} viewport={:?} content={content:?} scroll={offset:?} opening={opening}",
                        items.len(),
                        self.tools.highlight,
                        ctx.screen_rect(),
                        self.tools.anchor,
                        response.response.rect,
                        viewport,
                    ),
                );
            }
            if !opening && response.response.clicked_elsewhere() {
                parent_outside = true;
                trace_menu(
                    ctx,
                    "outside",
                    format!(
                        "outside-click menu={g} child_open={} opening={opening} popup={:?}",
                        self.tools.file_list.is_some(),
                        response.response.rect,
                    ),
                );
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
            trace_menu(
                ctx,
                "close",
                format!(
                    "close reason=outside-click menu={:?} child_contains={child_contains}",
                    self.tools.menu,
                ),
            );
            self.tools.menu = None;
            self.tools.file_list = None;
        }
        if let Some(id) = command {
            trace_menu(
                ctx,
                "command",
                format!(
                    "close reason=command menu={:?} command_id={id} dialog_before={dialog_active} modal_before={modal_active} vi_before={vi_command_active}",
                    self.tools.menu,
                ),
            );
            self.tools.menu = None;
            self.tools.file_list = None;
            self.command(ctx, id)
        }
        trace_menu(
            ctx,
            "menubar",
            format!(
                "menubar visible_groups={visible_menus}/{} available_width={menu_width:.1} disabled={disabled}",
                GROUPS.len(),
            ),
        );
        trace_menu(
            ctx,
            "state",
            format!(
                "state menu={:?} file_list={:?} highlight={} opened_by={open_source:?} disabled={disabled} reason_dialog={dialog_active} reason_modal={modal_active} reason_macro_playback={playback_active} reason_vi_command={vi_command_active} document_has_path={} document_modified={} screen={:?}",
                self.tools.menu,
                self.tools.file_list,
                self.tools.highlight,
                self.tabs[self.active].doc.path().is_some(),
                self.tabs[self.active].doc.dirty(),
                ctx.screen_rect(),
            ),
        );
    }
}
#[test]
fn menus_cover_every_command() {
    let mut ids = GROUPS
        .iter()
        .flat_map(|g| g.2.iter().copied())
        .collect::<Vec<_>>();
    ids.sort();
    assert_eq!(
        ids,
        (1..=42)
            .chain([44, 45, 46, 47, 48, 49, 50, 51])
            .collect::<Vec<_>>()
    );
}

#[test]
fn file_menu_draws_recent_pinned_and_history_commands() {
    use eframe::egui::{RawInput, Rect, epaint::Shape, pos2, vec2};
    let ctx = Context::default();
    let mut editor = Editor::default();
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 900.))),
            events: vec![Event::Key {
                key: Key::F,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::ALT,
            }],
            ..Default::default()
        },
        |ctx| editor.menu_bar(ctx),
    );
    let output = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 900.))),
            ..Default::default()
        },
        |ctx| editor.menu_bar(ctx),
    );
    let labels = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Text(text) => Some(text.galley.job.text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    for expected in [
        "最近のファイル ▶",
        "ピン留めしたファイル ▶",
        "現在のファイルをピン留め",
        "履歴を消去",
    ] {
        assert!(
            labels.iter().any(|label| label.contains(expected)),
            "missing {expected}; labels: {labels:?}"
        );
    }
}

#[test]
fn switching_from_short_macro_menu_keeps_all_file_menu_items_visible() {
    use eframe::egui::{RawInput, Rect, epaint::Shape, pos2, vec2};

    let ctx = Context::default();
    let mut editor = Editor::default();
    let screen = Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 900.)));

    let _ = ctx.run(
        RawInput {
            screen_rect: screen,
            events: vec![Event::Key {
                key: Key::M,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::ALT,
            }],
            ..Default::default()
        },
        |ctx| editor.menu_bar(ctx),
    );
    assert_eq!(editor.tools.menu, Some(4));

    let _ = ctx.run(
        RawInput {
            screen_rect: screen,
            events: vec![Event::Key {
                key: Key::F,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::ALT,
            }],
            ..Default::default()
        },
        |ctx| editor.menu_bar(ctx),
    );
    assert_eq!(editor.tools.menu, Some(0));

    let output = ctx.run(
        RawInput {
            screen_rect: screen,
            ..Default::default()
        },
        |ctx| editor.menu_bar(ctx),
    );

    let labels = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Text(text) => Some(text.galley.job.text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    for expected in [
        "最近のファイル ▶",
        "ピン留めしたファイル ▶",
        "履歴を消去",
        "終了",
    ] {
        assert!(
            labels.iter().any(|label| label.contains(expected)),
            "file menu clipped {expected} after switching from the short macro menu: {labels:?}"
        );
    }
}

#[test]
fn settings_menu_draws_disabled_color_settings_entry() {
    use eframe::egui::{RawInput, Rect, epaint::Shape, pos2, vec2};
    let ctx = Context::default();
    let mut editor = Editor::default();
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 900.))),
            events: vec![Event::Key {
                key: Key::O,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::ALT,
            }],
            ..Default::default()
        },
        |ctx| editor.menu_bar(ctx),
    );
    let output = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 900.))),
            ..Default::default()
        },
        |ctx| editor.menu_bar(ctx),
    );
    assert!(!editor.enabled(49));
    assert!(output.shapes.iter().any(|shape| match &shape.shape {
        Shape::Text(text) => text.galley.job.text.contains("カラー設定…"),
        _ => false,
    }));
}
