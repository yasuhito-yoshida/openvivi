use super::*;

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
fn settings_menu_draws_color_settings_entry() {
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
    assert!(editor.enabled(49));
    assert!(output.shapes.iter().any(|shape| match &shape.shape {
        Shape::Text(text) => text.galley.job.text.contains("カラー設定…"),
        _ => false,
    }));
}
