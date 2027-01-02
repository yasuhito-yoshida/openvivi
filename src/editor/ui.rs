use super::{Editor, Mode};
use eframe::egui::{scroll_area::ScrollBarVisibility, *};

const RULER: f32 = 32.;
const SIDE: f32 = 44.;
const BLACK: Color32 = Color32::BLACK;

impl Editor {
    pub(super) fn status(&mut self, ctx: &Context) {
        let mut source_mode = self.tabs[self.active].source_mode;
        TopBottomPanel::bottom("status")
            .exact_height(crate::appearance::row_height(ctx).max(32.))
            .frame(
                Frame::NONE
                    .fill(Color32::from_gray(239))
                    .inner_margin(Margin::symmetric(8, 2)),
            )
            .show(ctx, |ui| {
                if self.color_settings_open {
                    ui.disable();
                }
                ui.horizontal_centered(|ui| {
                    ui.label(if self.tabs[self.active].mode == Mode::Normal {
                        "NORMAL"
                    } else {
                        "INSERT"
                    });
                    if self.tools.recording {
                        ui.colored_label(Color32::RED, "REC");
                    }
                    if self.tabs[self.active].edit.rect {
                        ui.label("矩形");
                    }
                    ComboBox::from_id_salt("source-language-mode")
                        .selected_text(format!("言語: {}", source_mode.label()))
                        .show_ui(ui, |ui| {
                            for mode in [
                                super::tabs::SourceMode::Auto,
                                super::tabs::SourceMode::None,
                                super::tabs::SourceMode::C,
                                super::tabs::SourceMode::Python,
                                super::tabs::SourceMode::Bash,
                            ] {
                                ui.selectable_value(&mut source_mode, mode, mode.label());
                            }
                        });
                    ui.add(
                        Label::new(RichText::new(&self.error).color(Color32::DARK_RED)).truncate(),
                    )
                    .on_hover_text(&self.error);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let doc = &self.tabs[self.active].doc;
                        ui.label(format!(
                            "読込 {} / 保存 {} / {}",
                            doc.read_encoding.map_or("未読込", |e| e.label()),
                            doc.encoding.label(),
                            if doc.crlf { "CRLF" } else { "LF" }
                        ));
                        ui.separator();
                        ui.label(format!(
                            "全 {} 行",
                            self.tabs[self.active].doc.text.matches('\n').count() + 1
                        ));
                        ui.separator();
                        ui.label(format!(
                            "{} 行   {} 列",
                            self.tabs[self.active].position.0 + 1,
                            self.tabs[self.active].position.1 + 1
                        ));
                    });
                });
            });
        self.tabs[self.active].source_mode = source_mode;
    }
    pub(super) fn body(&mut self, ctx: &Context) {
        let blocked = self.blocked();
        let playing = self.tools.play.is_some();
        let syntax_colors = self.preferences.syntax_colors;
        let source_size = f32::from(self.preferences.editor_size);
        let show_ruler = self.preferences.ruler;
        let show_eof = self.preferences.eof_marker;
        let show_current_line = self.preferences.current_line;
        let ruler_height = if show_ruler { RULER } else { 0. };
        let tab = &mut self.tabs[self.active];
        CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::WHITE))
            .show(ctx, |ui| {
                if blocked {
                    ui.disable()
                }
                let font = FontId::monospace(source_size);
                let cell = ui.fonts(|f| f.glyph_width(&font, '0'));
                let gutter = if tab.show_line_numbers.0 {
                    let digits = (tab.doc.text.matches('\n').count() + 1)
                        .to_string()
                        .len()
                        .max(4);
                    120. + cell * (digits - 4) as f32
                } else {
                    0.
                };
                let full = ui.max_rect();
                let origin = full.min + vec2(SIDE + gutter, ruler_height);
                let area = Rect::from_min_max(origin, full.max);
                let painter = ui.painter().clone();
                let side = Rect::from_min_size(full.min, vec2(SIDE, full.height()));
                painter.rect_filled(side, 0., Color32::from_gray(239));
                painter.rect_stroke(
                    Rect::from_min_size(side.min + vec2(7., 2.), Vec2::splat(29.)),
                    0.,
                    Stroke::new(1_f32, Color32::RED),
                    StrokeKind::Inside,
                );
                painter.rect_filled(
                    Rect::from_min_size(side.right_top(), vec2(gutter, full.height())),
                    0.,
                    Color32::from_gray(208),
                );
                painter.rect_filled(
                    Rect::from_min_max(side.right_top(), pos2(full.right(), origin.y)),
                    0.,
                    Color32::from_gray(192),
                );
                let rule = Stroke::new(1_f32, Color32::DARK_GRAY);
                painter.vline(side.right(), side.y_range(), rule);
                painter.hline(side.right()..=full.right(), origin.y - 1., rule);
                let restore = tab.restore_scroll.take();
                let scroll = ui
                    .scope_builder(UiBuilder::new().max_rect(area), |ui| {
                        ui.spacing_mut().scroll = style::ScrollStyle::solid();
                        ui.spacing_mut().scroll.bar_width = 16.;
                        ScrollArea::both()
                            .scroll_offset(restore.unwrap_or(tab.last_scroll))
                            .id_salt(tab.id)
                            .auto_shrink([false, false])
                            .drag_to_scroll(false)
                            .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
                            .show(ui, |ui| {
                                let source_path = tab.doc.path().map(|path| path.to_path_buf());
                                let mut layout = |ui: &Ui, text: &str, wrap_width: f32| {
                                    if let Some(job) = super::syntax::source_layout_job_for(
                                        source_path
                                            .as_deref()
                                            .unwrap_or_else(|| std::path::Path::new("")),
                                        tab.source_mode.override_name(),
                                        text,
                                        font.clone(),
                                        wrap_width,
                                        &syntax_colors,
                                    ) {
                                        ui.fonts(|fonts| fonts.layout_job(job))
                                    } else {
                                        ui.fonts(|fonts| {
                                            fonts.layout(
                                                text.to_owned(),
                                                font.clone(),
                                                ui.visuals().text_color(),
                                                wrap_width,
                                            )
                                        })
                                    }
                                };
                                let id = if tab.edit.table {
                                    Id::new(("table", tab.id))
                                } else {
                                    Id::new(("doc", tab.id))
                                };
                                if !blocked && !tab.markdown.focused && !self.agent.input_focused {
                                    ui.memory_mut(|m| m.request_focus(id));
                                }
                                let before = if !playing
                                    && !tab.locked()
                                    && ui.input(|i| {
                                        i.events.iter().any(|e| {
                                            matches!(
                                                e,
                                                Event::Text(_)
                                                    | Event::Paste(_)
                                                    | Event::Cut
                                                    | Event::Ime(_)
                                                    | Event::Key { pressed: true, .. }
                                            )
                                        })
                                    }) {
                                    Some(tab.snapshot())
                                } else {
                                    None
                                };
                                let mut table = String::new();
                                if tab.edit.table {
                                    table = super::edit::table_text(
                                        &tab.doc.text,
                                        tab.effective_tab_width(),
                                    );
                                }
                                let mut view = if tab.edit.table {
                                    table.as_str()
                                } else {
                                    tab.doc.text.as_str()
                                };
                                if tab.edit.rect && !tab.edit.table {
                                    ui.visuals_mut().selection.bg_fill = Color32::TRANSPARENT;
                                }
                                let widget = if tab.locked() {
                                    TextEdit::multiline(&mut view)
                                } else {
                                    TextEdit::multiline(&mut tab.doc.text)
                                };
                                let out = widget
                                    .id(id)
                                    .font(font.clone())
                                    .margin(0)
                                    .frame(false)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(1)
                                    .min_size((area.size() - Vec2::splat(22.)).max(Vec2::ZERO))
                                    .layouter(&mut layout)
                                    .lock_focus(true)
                                    .cursor_at_end(false)
                                    .show(ui);
                                if out.response.changed()
                                    && let Some(old) = before
                                {
                                    tab.remember(old)
                                }
                                if tab.edit.scroll
                                    && let Some(range) = out.cursor_range
                                {
                                    ui.scroll_to_rect(
                                        out.galley
                                            .pos_from_cursor(&range.primary)
                                            .translate(out.galley_pos.to_vec2()),
                                        None,
                                    );
                                    tab.edit.scroll = false;
                                }
                                let end = out
                                    .galley
                                    .pos_from_cursor(&out.galley.end())
                                    .translate(out.galley_pos.to_vec2());
                                if show_eof {
                                    let eof = ui.painter().text(
                                        end.left_center(),
                                        Align2::LEFT_CENTER,
                                        "[EOF]",
                                        font.clone(),
                                        Color32::BLUE,
                                    );
                                    ui.expand_to_include_rect(eof);
                                }
                                out
                            })
                    })
                    .inner;
                tab.last_scroll = scroll.state.offset;
                let view = scroll.inner_rect;
                let out = scroll.inner;
                let base = out.galley_pos;
                let range = out
                    .cursor_range
                    .or_else(|| out.state.cursor.range(&out.galley))
                    .unwrap_or_default();
                if !tab.edit.table
                    && let Some(range) = out.cursor_range
                {
                    let r = range.as_sorted_char_range();
                    tab.selected = !range.is_empty();
                    tab.edit.selection = super::edit::byte(&tab.doc.text, r.start)
                        ..super::edit::byte(&tab.doc.text, r.end);
                }
                if tab.edit.rect && tab.selected && !tab.edit.table {
                    let p = painter.with_clip_rect(view);
                    let mut start = 0;
                    let mut chars = 0;
                    for block in tab.blocks() {
                        chars += tab.doc.text[start..block.start].chars().count();
                        let left = out.galley.pos_from_ccursor(text::CCursor::new(chars));
                        chars += tab.doc.text[block.clone()].chars().count();
                        start = block.end;
                        let right = out.galley.pos_from_ccursor(text::CCursor::new(chars));
                        p.rect_filled(
                            Rect::from_min_max(left.min, right.max).translate(base.to_vec2()),
                            0.,
                            Color32::from_rgba_unmultiplied(45, 135, 235, 85),
                        );
                    }
                }
                let caret = out
                    .galley
                    .pos_from_cursor(&range.primary)
                    .translate(base.to_vec2());
                let position = (
                    range.primary.rcursor.row,
                    if tab.edit.table {
                        ((caret.left() - base.x) / cell).round() as usize
                    } else {
                        let index = super::edit::byte(&tab.doc.text, range.primary.ccursor.index);
                        super::edit::width_with_tab(
                            tab.doc.text[..index].rsplit('\n').next().unwrap(),
                            tab.effective_tab_width(),
                        )
                    },
                );
                if tab.position != position {
                    tab.position = position;
                    ctx.request_repaint();
                }
                let rows = Rect::from_min_max(pos2(side.right(), view.top()), view.max);
                let left = painter.with_clip_rect(rows);
                if tab.show_line_numbers.0 {
                    for (i, row) in out.galley.rows.iter().enumerate() {
                        let y = base.y + row.rect.center().y;
                        if y + row.rect.height() < view.top() {
                            continue;
                        }
                        if y - row.rect.height() > view.bottom() {
                            break;
                        }
                        left.text(
                            pos2(origin.x - 28., y),
                            Align2::RIGHT_CENTER,
                            (i + 1).to_string(),
                            font.clone(),
                            BLACK,
                        );
                    }
                }
                if show_current_line {
                    left.hline(
                        rows.x_range(),
                        caret.bottom() - 0.5,
                        Stroke::new(1_f32, Color32::RED),
                    );
                }
                if show_ruler {
                    let ruler = painter.with_clip_rect(Rect::from_min_max(
                        pos2(origin.x, full.top()),
                        view.right_top(),
                    ));
                    let mid = origin.y - RULER / 2.;
                    ruler.hline(view.x_range(), mid, rule);
                    let first = ((origin.x - base.x) / cell).floor() as usize;
                    for n in first..=first + (view.width() / cell).ceil() as usize {
                        let x = base.x + n as f32 * cell;
                        if n > 0 && n % 10 == 0 {
                            ruler.rect_filled(
                                Rect::from_center_size(pos2(x, mid), vec2(cell + 5., RULER)),
                                0.,
                                Color32::from_gray(192),
                            );
                            ruler.text(
                                pos2(x, mid),
                                Align2::CENTER_CENTER,
                                ((n / 10) % 10).to_string(),
                                font.clone(),
                                BLACK,
                            );
                        } else {
                            let h = if n % 5 == 0 { 6. } else { 2. };
                            ruler.vline(x, mid - h..=mid + h, rule);
                        }
                    }
                    ruler.rect_filled(
                        Rect::from_min_size(pos2(caret.left(), full.top()), vec2(cell, RULER / 2.)),
                        0.,
                        Color32::DARK_GRAY,
                    );
                }
            });
    }
}
