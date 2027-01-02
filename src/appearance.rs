use eframe::egui::*;
use std::fs;

pub const UI_SIZE: f32 = 16.;
pub const UI_HEADING_SIZE: f32 = 20.;
pub const SOURCE_SIZE: f32 = 30.;
pub const MARKDOWN_SIZE: f32 = 18.;
pub const TEXT_COLOR: Color32 = Color32::from_rgb(32, 32, 32);

pub fn ui_size(ctx: &Context) -> f32 {
    ctx.style()
        .text_styles
        .get(&TextStyle::Body)
        .map_or(UI_SIZE, |font| font.size.max(UI_SIZE))
}
pub fn apply_sizes(ctx: &Context, ui_size: u8) {
    let size = f32::from(ui_size);
    ctx.style_mut(|style| {
        for (kind, font_size) in [
            (TextStyle::Body, size),
            (TextStyle::Button, size),
            (TextStyle::Small, size),
            (TextStyle::Heading, size + 4.),
        ] {
            style
                .text_styles
                .insert(kind, FontId::proportional(font_size));
        }
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::monospace(MARKDOWN_SIZE + size - UI_SIZE),
        );
    });
}
pub fn markdown_size(ctx: &Context) -> f32 {
    MARKDOWN_SIZE + ui_size(ctx) - UI_SIZE
}
pub fn code_size(ctx: &Context) -> f32 {
    markdown_size(ctx)
}
pub fn heading_size(ctx: &Context, level: usize) -> f32 {
    markdown_size(ctx) + [14., 10., 6., 4., 2., 0.][level.saturating_sub(1).min(5)]
}
pub fn row_height(ctx: &Context) -> f32 {
    let font = FontId::proportional(ui_size(ctx));
    ctx.fonts(|fonts| fonts.row_height(&font)) + 12.
}
#[derive(Clone, Debug)]
pub struct LoadedFont {
    pub role: String,
    pub family: String,
    pub index: u32,
    pub weight: u16,
}
#[derive(Clone, Default)]
pub struct FontReport {
    pub loaded: Vec<LoadedFont>,
    pub missing: Vec<String>,
}
fn load_font(
    fonts: &mut FontDefinitions,
    paths: &[&str],
    index: u32,
    expected: &str,
    key: &str,
    role: &str,
) -> Option<LoadedFont> {
    for path in paths {
        let Ok(data) = fs::read(path) else { continue };
        let Ok(face) = ttf_parser::Face::parse(&data, index) else {
            continue;
        };
        let family = face
            .names()
            .into_iter()
            .filter(|n| n.name_id == 1)
            .filter_map(|n| n.to_string())
            .find(|n| n == expected);
        if family.is_none() || face.weight().to_number() != 400 {
            continue;
        }
        let mut font = FontData::from_owned(data);
        font.index = index;
        fonts.font_data.insert(key.into(), font.into());
        return Some(LoadedFont {
            role: role.into(),
            family: expected.into(),
            index,
            weight: 400,
        });
    }
    None
}
pub fn font_report(ctx: &Context) -> FontReport {
    ctx.data(|data| data.get_temp::<FontReport>(Id::new("font-report")))
        .unwrap_or_default()
}
pub fn configure(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mut report = FontReport::default();
    let mut proportional = vec![];
    let mut mono = vec![];
    if let Some(font) = load_font(
        &mut fonts,
        &[
            "C:/Windows/Fonts/segoeui.ttf",
            "/mnt/c/Windows/Fonts/segoeui.ttf",
        ],
        0,
        "Segoe UI",
        "ui-latin",
        "UI・Markdown欧文",
    ) {
        proportional.push("ui-latin".into());
        report.loaded.push(font)
    } else {
        report
            .missing
            .push("Segoe UIは未導入。内蔵欧文フォントを使用".into())
    }
    let japanese = load_font(
        &mut fonts,
        &[
            "C:/Windows/Fonts/YuGothM.ttc",
            "/mnt/c/Windows/Fonts/YuGothM.ttc",
        ],
        1,
        "Yu Gothic UI",
        "ui-japanese",
        "UI・Markdown日本語",
    )
    .or_else(|| {
        load_font(
            &mut fonts,
            &[
                "C:/Windows/Fonts/meiryo.ttc",
                "/mnt/c/Windows/Fonts/meiryo.ttc",
            ],
            2,
            "Meiryo UI",
            "ui-japanese",
            "UI・Markdown日本語",
        )
    })
    .or_else(|| {
        load_font(
            &mut fonts,
            &["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"],
            0,
            "Noto Sans CJK JP",
            "ui-japanese",
            "UI・Markdown日本語",
        )
    });
    if let Some(font) = japanese {
        proportional.push("ui-japanese".into());
        report.loaded.push(font)
    } else {
        report
            .missing
            .push("日本語UIフォントが見つかりません".into())
    }
    let editor = load_font(
        &mut fonts,
        &[
            "C:/Windows/Fonts/msgothic.ttc",
            "/mnt/c/Windows/Fonts/msgothic.ttc",
        ],
        0,
        "MS Gothic",
        "source",
        "ソース・表示コード",
    )
    .or_else(|| {
        load_font(
            &mut fonts,
            &["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"],
            0,
            "Noto Sans CJK JP",
            "source",
            "ソース・表示コード",
        )
    });
    if let Some(font) = editor {
        mono.push("source".into());
        report.loaded.push(font)
    } else {
        report
            .missing
            .push("等幅日本語フォントが見つかりません。内蔵等幅を使用".into())
    }
    for (family, mut selected) in [
        (FontFamily::Proportional, proportional),
        (FontFamily::Monospace, mono),
    ] {
        selected.append(fonts.families.get_mut(&family).unwrap());
        fonts.families.insert(family, selected);
    }
    ctx.set_fonts(fonts);
    ctx.data_mut(|data| data.insert_temp(Id::new("font-report"), report));
    ctx.set_visuals(Visuals::light());
    ctx.style_mut(|style| {
        for (kind, size) in [
            (TextStyle::Body, UI_SIZE),
            (TextStyle::Button, UI_SIZE),
            (TextStyle::Small, UI_SIZE),
            (TextStyle::Heading, UI_HEADING_SIZE),
        ] {
            style.text_styles.insert(kind, FontId::proportional(size));
        }
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(MARKDOWN_SIZE));
        style.visuals.widgets.noninteractive.fg_stroke.color = TEXT_COLOR;
        style.visuals.widgets.inactive.fg_stroke.color = TEXT_COLOR;
        style.spacing.interact_size = vec2(40., 32.);
        style.spacing.button_padding = vec2(10., 6.);
        style.spacing.item_spacing = vec2(8., 6.);
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roles_and_regular_faces() {
        let ctx = Context::default();
        configure(&ctx);
        assert_eq!(ui_size(&ctx), 16.);
        assert_eq!(markdown_size(&ctx), 18.);
        assert_eq!(
            (1..=6).map(|n| heading_size(&ctx, n)).collect::<Vec<_>>(),
            [32., 28., 24., 22., 20., 18.]
        );
        let report = font_report(&ctx);
        if std::path::Path::new("/mnt/c/Windows/Fonts/YuGothM.ttc").exists() {
            assert!(
                report
                    .loaded
                    .iter()
                    .any(|font| font.family == "Yu Gothic UI" && font.index == 1)
            );
        }
        for font in report.loaded {
            assert_eq!(font.weight, 400);
            if font.family == "Yu Gothic UI" {
                assert_eq!(font.index, 1)
            }
        }
        // Explicitly reject the ordinary body face from the old font path.
        let mut definitions = FontDefinitions::default();
        assert!(
            load_font(
                &mut definitions,
                &["/mnt/c/Windows/Fonts/YuGothR.ttc"],
                0,
                "Yu Gothic UI",
                "reject",
                "test"
            )
            .is_none()
        );
    }
}
