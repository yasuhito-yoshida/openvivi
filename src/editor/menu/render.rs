use super::*;

impl Editor {
    pub(in crate::editor) fn menu_bar(&mut self, ctx: &Context) {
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
                            super::super::file_menu::FileList::Recent
                        } else {
                            super::super::file_menu::FileList::Pinned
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
                                    r.on_disabled_hover_text(
                                        "現在のモード・選択範囲または履歴では実行できません",
                                    );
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
                super::super::file_menu::FileList::Recent
            } else {
                super::super::file_menu::FileList::Pinned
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
