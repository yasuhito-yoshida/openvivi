use super::Editor;
use eframe::egui::*;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum FileList {
    Recent,
    Pinned,
}
impl Editor {
    pub(super) fn toggle_file_pin(&mut self, path: &Path) {
        if let Err(e) = self.recent.toggle_pin(path) {
            self.tools
                .log
                .push(format!("ピン留め設定を保存できません — {e}"))
        }
    }
    pub(super) fn file_list_paths(&self, list: FileList) -> &[PathBuf] {
        match list {
            FileList::Recent => &self.recent.files,
            FileList::Pinned => &self.recent.pinned,
        }
    }
    pub(super) fn open_file_list(&mut self, list: FileList, anchor: Pos2) {
        self.tools.file_list = Some(list);
        self.tools.file_list_index = 0;
        self.tools.file_list_reveal = true;
        self.tools.file_list_anchor = anchor;
        self.tools.menu = Some(0);
    }
    pub(super) fn file_list_keys(&mut self, ctx: &Context) -> Option<usize> {
        let list = self.tools.file_list?;
        let len = self.file_list_paths(list).len();
        let count = len + usize::from(list == FileList::Recent);
        let i = self.tools.file_list_index.min(count.saturating_sub(1));
        self.tools.file_list_index = i;
        if ctx.input(|i| {
            i.key_pressed(Key::ArrowUp)
                || i.key_pressed(Key::ArrowDown)
                || i.key_pressed(Key::Delete)
        }) {
            self.tools.file_list_reveal = true;
        }
        let key = |key| ctx.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        if key(Key::Escape) || key(Key::ArrowLeft) {
            self.tools.file_list = None;
            return None;
        }
        if key(Key::ArrowUp) {
            self.tools.file_list_index = if count > 0 {
                (i + count - 1) % count
            } else {
                0
            };
        } else if key(Key::ArrowDown) {
            self.tools.file_list_index = if count > 0 { (i + 1) % count } else { 0 };
        } else if (key(Key::Space) || list == FileList::Pinned && key(Key::Delete)) && i < len {
            let path = self.file_list_paths(list)[i].clone();
            self.toggle_file_pin(&path);
        } else if key(Key::Enter) {
            if i < len {
                return Some(if list == FileList::Recent {
                    100 + i
                } else {
                    1000 + i
                });
            }
            if list == FileList::Recent && !self.recent.files.is_empty() {
                return Some(44);
            }
        }
        None
    }
    pub(super) fn file_list_popup(&mut self, ctx: &Context) -> (Option<usize>, bool) {
        let Some(list) = self.tools.file_list else {
            return (None, false);
        };
        let paths = self.file_list_paths(list).to_vec();
        let reveal = std::mem::take(&mut self.tools.file_list_reveal);
        let mut command = None;
        let mut toggle = None;
        let available = ctx.screen_rect().shrink(8.);
        let width = 560_f32.min(available.width());
        let height = (paths.len() as f32 * 40. + 106.).min(available.height());
        let x = if self.tools.file_list_anchor.x + width <= available.right() {
            self.tools.file_list_anchor.x
        } else {
            (self.tools.anchor.x - width).max(available.left())
        };
        let y = self
            .tools
            .file_list_anchor
            .y
            .min(available.bottom() - height)
            .max(available.top());
        let response = Area::new(Id::new("file-list-submenu"))
            .order(Order::Foreground)
            .fixed_pos(pos2(x, y))
            .constrain_to(available)
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width((width - 20.).max(100.));
                    ui.strong(if list == FileList::Recent {
                        "最近のファイル（最大10件）"
                    } else {
                        "ピン留めしたファイル"
                    });
                    if paths.is_empty() {
                        ui.label(if list == FileList::Recent {
                            "最近のファイルはありません"
                        } else {
                            "ピン留めしたファイルはありません"
                        });
                    }
                    ScrollArea::vertical()
                        .max_height((available.height() - 120.).max(40.))
                        .show(ui, |ui| {
                            for (index, path) in paths.iter().enumerate() {
                                let pinned = self.recent.is_pinned(path);
                                ui.horizontal(|ui| {
                                    let pin = ui
                                        .add(
                                            Button::new(if pinned { "★" } else { "☆" })
                                                .min_size(vec2(32., 32.)),
                                        )
                                        .on_hover_text(if pinned {
                                            "ピン留めを解除"
                                        } else {
                                            "ピン留めする"
                                        });
                                    if pin.clicked() {
                                        toggle = Some(path.clone());
                                    }
                                    let name =
                                        path.file_name().unwrap_or_default().to_string_lossy();
                                    let parent = path
                                        .parent()
                                        .map(|p| p.display().to_string())
                                        .unwrap_or_default();
                                    let selected = index == self.tools.file_list_index;
                                    let row_height = crate::appearance::row_height(ctx);
                                    let r = ui
                                        .allocate_ui_with_layout(
                                            vec2(ui.available_width(), row_height),
                                            Layout::left_to_right(Align::Center),
                                            |ui| {
                                                let response = ui.add_sized(
                                                    vec2(ui.available_width(), row_height),
                                                    Button::new("").truncate().selected(selected),
                                                );
                                                let text_rect = response.rect.shrink2(vec2(8., 0.));
                                                ui.painter().with_clip_rect(text_rect).text(
                                                    text_rect.left_center(),
                                                    Align2::LEFT_CENTER,
                                                    format!("{}  {} — {}", index + 1, name, parent),
                                                    FontId::proportional(
                                                        crate::appearance::ui_size(ctx),
                                                    ),
                                                    ui.visuals().text_color(),
                                                );
                                                response
                                            },
                                        )
                                        .inner
                                        .on_hover_text(path.display().to_string());
                                    if r.clicked() {
                                        command = Some(if list == FileList::Recent {
                                            100 + index
                                        } else {
                                            1000 + index
                                        });
                                    }
                                    if selected && reveal {
                                        r.scroll_to_me(None);
                                    }
                                });
                            }
                            if list == FileList::Recent {
                                ui.separator();
                                let r = ui.add_enabled(
                                    !paths.is_empty(),
                                    Button::new("最近のファイルの履歴を消去")
                                        .selected(self.tools.file_list_index == paths.len()),
                                );
                                if self.tools.file_list_index == paths.len() && reveal {
                                    r.scroll_to_me(None);
                                }
                                if r.clicked() {
                                    command = Some(44)
                                }
                            }
                        });
                    ui.small("Space  ピン留め／解除  ·  ← / Esc  戻る");
                });
            });
        if let Some(path) = toggle {
            self.toggle_file_pin(&path)
        }
        // Outside clicks are handled together with the parent menu.
        (
            command,
            response
                .response
                .rect
                .contains(ctx.input(|i| i.pointer.interact_pos().unwrap_or(Pos2::ZERO))),
        )
    }
}
