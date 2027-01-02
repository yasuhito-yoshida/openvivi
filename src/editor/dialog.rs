use super::{Action, Editor};
use eframe::egui::*;
impl Action {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::New => "New",
            Self::Open => "開く",
            Self::Save => "Save",
            Self::SaveAs => "別名保存",
            Self::Close => "タブを閉じる",
            Self::Quit => "終了",
            Self::Overwrite => "上書き確認",
        }
    }
}
impl Editor {
    pub(super) fn show_dialog(&mut self, ctx: &Context) -> Option<Rect> {
        if let Some(a) = self.dialog {
            let bounds = ctx.screen_rect().shrink(16.);
            let frame = Frame::window(&ctx.style());
            let margin = frame.total_margin().sum();
            let max_width = bounds.width().clamp(0., 1200.);
            let desired = vec2(
                if matches!(a, Action::Open | Action::SaveAs) {
                    (bounds.width() * 0.8)
                        .min(max_width)
                        .max(360.)
                        .min(max_width)
                } else {
                    440_f32.min(max_width)
                },
                if matches!(a, Action::Open | Action::SaveAs) {
                    (bounds.height() * 0.8)
                        .clamp(300., 750.)
                        .min(bounds.height())
                } else {
                    (bounds.height() - 90.)
                        .clamp(180., 700.)
                        .min(bounds.height())
                },
            );
            let content_width = (max_width - margin.x - 8.).max(0.);
            let content_height =
                (bounds.height() - margin.y - crate::appearance::row_height(ctx)).max(0.);
            let path = matches!(a, Action::Open | Action::SaveAs);
            let initial_width = if desired.x >= max_width {
                desired.x - 8.
            } else {
                desired.x
            };
            let initial_position_size = vec2(initial_width, desired.y);
            Window::new(a.label())
                .id(Id::new(("editor-dialog", self.dialog_generation)))
                .collapsible(false)
                .resizable(path)
                .frame(frame)
                .default_size(vec2(
                    (desired.x - margin.x).max(0.),
                    (desired.y - margin.y - crate::appearance::row_height(ctx)).max(0.),
                ))
                .min_width(240_f32.min(content_width))
                .max_width(content_width)
                .min_height(if path {
                    240_f32.min(content_height)
                } else {
                    180_f32.min(content_height)
                })
                .max_height(content_height)
                .default_pos(bounds.center() - initial_position_size / 2.)
                .constrain_to(bounds)
                .vscroll(!path)
                .show(ctx, |ui| {
                    if path {
                        ui.set_min_height(ui.available_height());
                    }
                    if matches!(a, Action::Close | Action::Quit) {
                        ui.label("以下の変更を保存せずに破棄しますか？");
                        ScrollArea::vertical().max_height(180.).show(ui, |ui| {
                            for (i, tab) in self.tabs.iter().enumerate() {
                                if tab.doc.dirty() && (a == Action::Quit || i == self.active) {
                                    ui.add(Label::new(tab.description()).wrap());
                                }
                            }
                        });
                    }
                    let path = matches!(a, Action::Open | Action::SaveAs);
                    let mut enter = false;
                    if path {
                        enter = self.browser.show(
                            ui,
                            &mut self.input,
                            &mut self.error,
                            &mut self.focus,
                        );
                    } else if a == Action::Overwrite {
                        ui.add(
                            Label::new(format!(
                                "{} は既に存在します。上書きしますか？",
                                self.browser.resolve(&self.input).display()
                            ))
                            .wrap(),
                        );
                    }
                    ui.add(Label::new(RichText::new(&self.error).color(Color32::DARK_RED)).wrap());
                    ui.horizontal(|ui| {
                        if path {
                            self.browser.show_filter(ui);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let button_height = ui.spacing().interact_size.y;
                            let label = match a {
                                Action::SaveAs => "保存",
                                Action::Open => "開く",
                                Action::Overwrite => "上書き",
                                _ => "破棄",
                            };
                            let ok = ui.add_enabled(
                                !path || !self.input.is_empty(),
                                Button::new(label).min_size(vec2(84., button_height)),
                            );
                            let cancel =
                                ui.add_sized(vec2(112., button_height), Button::new("キャンセル"));
                            if !path && self.focus {
                                cancel.request_focus();
                                self.focus = false;
                            }
                            if cancel.clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                                if a == Action::Overwrite {
                                    self.dialog = Some(Action::SaveAs);
                                    self.focus = true;
                                } else {
                                    self.saving_all = false;
                                    self.dialog = None;
                                }
                                self.error.clear()
                            } else if ok.clicked() || enter && !self.input.is_empty() {
                                if path && self.browser.resolve(&self.input).is_dir() {
                                    let folder = self.browser.resolve(&self.input);
                                    match self.browser.navigate(folder) {
                                        Ok(()) => {
                                            self.input.clear();
                                            self.error.clear()
                                        }
                                        Err(e) => self.error = e,
                                    }
                                } else {
                                    self.run(a, ctx)
                                }
                            }
                        });
                    });
                })
                .map(|response| response.response.rect)
        } else {
            None
        }
    }
}
