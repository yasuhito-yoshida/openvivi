use super::Editor;
use eframe::egui::*;
use resvg::{tiny_skia, usvg};

pub(super) const NAMES: [&str; 37] = [
    "新規作成",
    "開く",
    "保存",
    "すべて保存",
    "切り取り",
    "コピー",
    "貼り付け",
    "元に戻す",
    "やり直す",
    "左揃え",
    "中央揃え",
    "右揃え",
    "記録開始・停止",
    "再生",
    "検索",
    "次を検索",
    "前を検索",
    "置換",
    "GREP 検索",
    "検索結果一覧",
    "前の結果",
    "次の結果",
    "結果にジャンプ",
    "表モード",
    "矩形選択",
    "矩形貼り付け",
    "読み取り専用",
    "行を上へ移動",
    "行を下へ移動",
    "インデントを減らす",
    "インデントを増やす",
    "印刷",
    "印刷プレビュー",
    "メッセージ",
    "バージョン情報",
    "Markdownプレビュー",
    "Codexペイン",
];
const BREAKS: [usize; 10] = [4, 9, 12, 14, 23, 26, 31, 33, 35, 36];

fn start(i: usize) -> f32 {
    8. + 40. * i as f32 + 16. * BREAKS.iter().filter(|&&n| n <= i).count() as f32
}

// The screen drawing is the single source for the icon artwork.
fn atlas(ctx: &Context) -> TextureHandle {
    let tree = usvg::Tree::from_str(
        include_str!("../../spec/main-window.svg"),
        &Default::default(),
    )
    .expect("main-window.svg");
    let scale = if ctx.input(|i| i.max_texture_side) >= 3200 {
        2
    } else {
        1
    };
    let mut pixels = tiny_skia::Pixmap::new(1600 * scale, 48 * scale).unwrap();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale as f32, scale as f32),
        &mut pixels.as_mut(),
    );
    ctx.load_texture(
        "toolbar",
        ColorImage::from_rgba_premultiplied(
            [pixels.width() as usize, pixels.height() as usize],
            pixels.data(),
        ),
        TextureOptions::LINEAR,
    )
}

impl Editor {
    pub(super) fn toolbar(&mut self, ctx: &Context) {
        let texture = self.icons.get_or_insert_with(|| atlas(ctx)).id();
        let md = self
            .md_icon
            .get_or_insert_with(|| {
                let tree = usvg::Tree::from_str(
                    include_str!("../../spec/markdown-preview.svg"),
                    &Default::default(),
                )
                .unwrap();
                let mut pix = tiny_skia::Pixmap::new(80, 80).unwrap();
                resvg::render(
                    &tree,
                    tiny_skia::Transform::from_scale(0.5, 0.5),
                    &mut pix.as_mut(),
                );
                ctx.load_texture(
                    "markdown-icon",
                    ColorImage::from_rgba_premultiplied([80, 80], pix.data()),
                    TextureOptions::LINEAR,
                )
            })
            .id();
        let codex = self
            .codex_icon
            .get_or_insert_with(|| {
                let tree = usvg::Tree::from_str(
                    include_str!("../../spec/codex-pane-icon.svg"),
                    &Default::default(),
                )
                .expect("codex-pane-icon.svg");
                let mut pix = tiny_skia::Pixmap::new(40, 40).unwrap();
                resvg::render(&tree, tiny_skia::Transform::identity(), &mut pix.as_mut());
                ctx.load_texture(
                    "codex-pane-icon",
                    ColorImage::from_rgba_premultiplied([40, 40], pix.data()),
                    TextureOptions::LINEAR,
                )
            })
            .id();
        let mut clicked = None;
        TopBottomPanel::top("tools")
            .frame(Frame::NONE.fill(Color32::from_gray(250)))
            .exact_height(48.)
            .show(ctx, |ui| {
                if self.blocked() {
                    ui.disable()
                }
                let rect = ui.max_rect();
                let width = rect.width();
                let all_visible = width >= 1648.;
                let count = if all_visible {
                    37
                } else {
                    (0..36)
                        .take_while(|&i| start(i) + 40. <= width - 96.)
                        .count()
                };
                let command_id = |i: usize| match i {
                    35 => 42,
                    36 => 48,
                    _ => i + 1,
                };
                let enabled = |i: usize| self.enabled(command_id(i));
                let button =
                    |i| Rect::from_min_size(rect.min + vec2(start(i), 4.), Vec2::splat(40.));
                for (i, name) in NAMES.iter().enumerate().take(count) {
                    let r = button(i);
                    if BREAKS.contains(&i) {
                        ui.painter().vline(
                            r.left() - 8.,
                            r.y_range(),
                            Stroke::new(1_f32, Color32::LIGHT_GRAY),
                        );
                    }
                    let on = enabled(i);
                    let resp = ui.interact(
                        r,
                        ui.id().with(i),
                        if on { Sense::click() } else { Sense::hover() },
                    );
                    if resp.clicked() {
                        clicked = Some(i)
                    }
                    if self.checked(command_id(i)) || on && resp.hovered() {
                        ui.painter()
                            .rect_filled(r, 2., Color32::from_rgb(208, 230, 255));
                    }
                    let uv = Rect::from_min_size(
                        pos2((start(i) + 8.) / 1600., 0.25),
                        vec2(24. / 1600., 0.5),
                    );
                    ui.painter().image(
                        if i == 35 {
                            md
                        } else if i == 36 {
                            codex
                        } else {
                            texture
                        },
                        if i >= 35 { r } else { r.shrink(8.) },
                        if i >= 35 {
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.))
                        } else {
                            uv
                        },
                        if on {
                            Color32::WHITE
                        } else {
                            Color32::from_rgba_premultiplied(160, 160, 160, 160)
                        },
                    );
                    let key = super::menu::shortcut(command_id(i));
                    resp.on_hover_text(format!(
                        "{name}  {key}{}",
                        if on {
                            ""
                        } else {
                            "（現在は使用できません）"
                        }
                    ));
                }
                if !all_visible {
                    let r = Rect::from_min_size(
                        pos2(rect.right() - 96., rect.top() + 4.),
                        Vec2::splat(40.),
                    );
                    ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
                        ui.spacing_mut().interact_size = vec2(40., 40.);
                        ui.menu_button("…", |ui| {
                            ScrollArea::vertical().max_height(330.).show(ui, |ui| {
                                for (i, name) in
                                    NAMES.iter().enumerate().skip(count).take(36 - count)
                                {
                                    if ui.add_enabled(enabled(i), Button::new(*name)).clicked() {
                                        clicked = Some(i);
                                        ui.close_menu();
                                    }
                                }
                            });
                        });
                    });

                    // Keep the Codex toggle visible at the end of the toolbar;
                    // the overflow menu represents the preceding hidden items.
                    let i = 36;
                    let r = Rect::from_min_size(
                        pos2(rect.right() - 48., rect.top() + 4.),
                        Vec2::splat(40.),
                    );
                    if BREAKS.contains(&i) {
                        ui.painter().vline(
                            r.left() - 8.,
                            r.y_range(),
                            Stroke::new(1_f32, Color32::LIGHT_GRAY),
                        );
                    }
                    let on = enabled(i);
                    let resp = ui.interact(
                        r,
                        ui.id().with(i),
                        if on { Sense::click() } else { Sense::hover() },
                    );
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                    if self.checked(command_id(i)) || on && resp.hovered() {
                        ui.painter()
                            .rect_filled(r, 2., Color32::from_rgb(208, 230, 255));
                    }
                    ui.painter().image(
                        codex,
                        r,
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        if on {
                            Color32::WHITE
                        } else {
                            Color32::from_rgba_premultiplied(160, 160, 160, 160)
                        },
                    );
                    resp.on_hover_text("Codexペイン");
                }
            });
        if let Some(i) = clicked {
            self.command(
                ctx,
                match i {
                    35 => 42,
                    36 => 48,
                    _ => i + 1,
                },
            )
        }
    }
}

#[test]
fn all_icons_fit() {
    let tree = usvg::Tree::from_str(
        include_str!("../../spec/main-window.svg"),
        &Default::default(),
    )
    .unwrap();
    for i in 0..35 {
        let bounds = tree
            .node_by_id(&format!("T{:02}", i + 1))
            .unwrap()
            .abs_bounding_box();
        assert!(bounds.left() >= start(i) + 8. && bounds.right() <= start(i) + 32.);
    }
    assert_eq!(start(34) + 48., 1544.);
}
