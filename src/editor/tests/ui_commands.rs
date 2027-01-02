use super::*;

#[test]
fn main_window_resize_hit_testing_covers_edges_and_corners() {
    use eframe::egui::{Rect, ResizeDirection, pos2};
    let rect = Rect::from_min_max(pos2(0., 0.), pos2(800., 600.));
    let cases = [
        (pos2(2., 300.), ResizeDirection::West),
        (pos2(788., 300.), ResizeDirection::East),
        (pos2(798., 300.), ResizeDirection::East),
        (pos2(400., 2.), ResizeDirection::North),
        (pos2(400., 598.), ResizeDirection::South),
        (pos2(2., 2.), ResizeDirection::NorthWest),
        (pos2(798., 2.), ResizeDirection::NorthEast),
        (pos2(2., 598.), ResizeDirection::SouthWest),
        (pos2(798., 598.), ResizeDirection::SouthEast),
        (pos2(788., 588.), ResizeDirection::SouthEast),
    ];
    for (pos, expected) in cases {
        assert_eq!(
            super::super::window::resize_direction(pos, rect, 14.),
            Some(expected)
        );
    }
    assert_eq!(
        super::super::window::resize_direction(pos2(400., 300.), rect, 14.),
        None
    );
}

#[test]
fn screen_keeps_markers_out_of_document_and_tracks_cursor() {
    use eframe::egui::{Context, Event, RawInput, Rect, pos2, vec2};
    let ctx = Context::default();
    let mut editor = Editor::default();
    let frame = |e: &mut Editor, events: Vec<Event>, width: f32| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(width, 480.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            e.toolbar(ctx);
            e.tab_bar(ctx);
            e.status(ctx);
            e.body(ctx);
        });
    };
    frame(&mut editor, vec![], 1600.);
    assert!(editor.tabs[editor.active].doc.text.is_empty());
    frame(&mut editor, vec![Event::Paste("日本語\nabc".into())], 900.);
    assert_eq!(editor.tabs[editor.active].doc.text, "日本語\nabc");
    assert_eq!(editor.tabs[editor.active].position, (1, 3));
    editor.add(Document::default());
    frame(&mut editor, vec![], 900.);
    editor.switch(0);
    frame(&mut editor, vec![], 1600.);
    assert_eq!(editor.tabs[editor.active].position, (1, 3));
}

#[test]
fn shortcuts_menu_and_guards() {
    let mut e = Editor::default();
    let ctx = Context::default();
    e.tabs[0].mode = Mode::Insert;
    frame(&mut e, &ctx, vec![]);
    frame(&mut e, &ctx, vec![Event::Text("A日本".into())]);
    assert_eq!(e.tabs[0].position, (0, 5));
    frame(&mut e, &ctx, vec![key(Key::F10, Modifiers::NONE)]);
    assert_eq!(e.tools.menu, Some(0));
    frame(&mut e, &ctx, vec![key(Key::ArrowRight, Modifiers::NONE)]);
    assert_eq!(e.tools.menu, Some(1));
    frame(&mut e, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    assert_eq!(e.tabs[0].mode, Mode::Insert);
    e.command(&ctx, 12);
    assert_eq!(e.tabs[0].doc.text, format!("{}A日本", " ".repeat(75)));
    frame(&mut e, &ctx, vec![key(Key::Z, Modifiers::COMMAND)]);
    assert_eq!(e.tabs[0].doc.text, "A日本");
    e.command(&ctx, 24);
    e.command(&ctx, 27);
    e.command(&ctx, 24);
    frame(&mut e, &ctx, vec![Event::Text("blocked".into())]);
    assert_eq!(e.tabs[0].doc.text, "A日本");
    assert!(!e.enabled(3));
    assert!(!e.enabled(18));
    e.command(&ctx, 27);
    assert!(e.enabled(18));
}

#[test]
fn macro_replay_is_one_edit() {
    let mut e = Editor::default();
    let ctx = Context::default();
    e.tabs[0].mode = Mode::Insert;
    frame(&mut e, &ctx, vec![]);
    assert!(!e.enabled(14));
    e.command(&ctx, 13);
    for c in ["a", "b"] {
        frame(&mut e, &ctx, vec![Event::Text(c.into())]);
    }
    e.command(&ctx, 13);
    e.command(&ctx, 14);
    for _ in 0..3 {
        frame(&mut e, &ctx, vec![])
    }
    assert_eq!(e.tabs[0].doc.text, "abab");
    e.command(&ctx, 8);
    assert_eq!(e.tabs[0].doc.text, "ab");
}

#[test]
fn unicode_blocks_and_lines() {
    let ctx = Context::default();
    let mut t = Tab::default();
    t.doc.text = "ab日\ncd本\nx".into();
    t.select(&ctx, 1..11);
    let blocks = t.blocks();
    assert_eq!(&t.doc.text[blocks[0].clone()], "b日");
    assert_eq!(&t.doc.text[blocks[1].clone()], "d本");
    t.lines_command(&ctx, 29);
    assert_eq!(t.doc.text, "x\nab日\ncd本");
    t.position = (1, 4);
    t.select(&ctx, 7..7);
    t.paste_columns(&ctx, "A\nB\nC");
    assert_eq!(t.doc.text, "x\nab日A\ncd本B\n    C");
}

#[test]
fn toolbar_and_menu_pointer_dispatch() {
    use eframe::egui::PointerButton;
    let mut e = Editor::default();
    let ctx = Context::default();
    frame(&mut e, &ctx, vec![]);
    let click = |e: &mut Editor, x, y| {
        let pos = pos2(x, y);
        for pressed in [true, false] {
            frame(
                e,
                &ctx,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    };
    click(&mut e, 28., 99.);
    assert_eq!(e.tabs.len(), 2);
    click(&mut e, 34., 60.);
    assert_eq!(e.tools.menu, Some(0));
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(e.tabs.len(), 3);
}

#[test]
fn search_dialog_does_not_edit_text() {
    let mut e = Editor::default();
    let ctx = Context::default();
    e.tabs[0].doc.text = "abc needle xyz".into();
    frame(&mut e, &ctx, vec![]);
    frame(&mut e, &ctx, vec![key(Key::F, Modifiers::COMMAND)]);
    assert_eq!(e.tools.window, Some(15));
    frame(&mut e, &ctx, vec![Event::Text("needle".into())]);
    assert_eq!(e.tools.search.query, "needle");
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    frame(&mut e, &ctx, vec![]);
    assert_eq!(e.tabs[0].doc.text, "abc needle xyz");
    assert_eq!(e.tabs[0].edit.selection, 4..10);
}

#[test]
fn every_modal_can_render_and_escape() {
    let mut e = Editor::default();
    let ctx = Context::default();
    frame(&mut e, &ctx, vec![]);
    for id in [2, 15, 18, 19, 32, 33, 35, 36, 49] {
        if id == 2 {
            e.open_picker_override = Some(Box::new(|_| Ok(None)));
        }
        e.command(&ctx, id);
        frame(&mut e, &ctx, vec![]);
        frame(&mut e, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
        assert!(!e.blocked(), "command {id}");
    }
}

#[test]
fn source_language_override_stays_with_its_tab() {
    let mut e = Editor::default();
    e.tabs[0].source_mode = super::super::tabs::SourceMode::Python;
    let mut doc = Document::default();
    doc.text = "int value;".into();
    e.add(doc);
    assert_eq!(
        e.tabs[0].source_mode,
        super::super::tabs::SourceMode::Python
    );
    assert_eq!(e.tabs[1].source_mode, super::super::tabs::SourceMode::Auto);
    e.switch(0);
    assert_eq!(
        e.tabs[e.active].source_mode,
        super::super::tabs::SourceMode::Python
    );
}

#[test]
fn larger_ui_font_keeps_menus_and_dialogs_usable() {
    let ctx = Context::default();
    crate::appearance::configure(&ctx);
    ctx.style_mut(|s| {
        for style in [
            eframe::egui::TextStyle::Body,
            eframe::egui::TextStyle::Button,
        ] {
            s.text_styles
                .insert(style, eframe::egui::FontId::proportional(24.));
        }
    });
    let mut e = Editor::default();
    frame(&mut e, &ctx, vec![]);
    assert!(crate::appearance::row_height(&ctx) >= 36.);
    frame(&mut e, &ctx, vec![key(Key::F10, Modifiers::NONE)]);
    assert_eq!(e.tools.menu, Some(0));
    frame(&mut e, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    e.open_picker_override = Some(Box::new(|_| Ok(None)));
    e.command(&ctx, 2);
    frame(&mut e, &ctx, vec![]);
    frame(&mut e, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(!e.blocked());
}

#[test]
fn font_information_uses_the_loaded_metadata() {
    let ctx = Context::default();
    crate::appearance::configure(&ctx);
    let mut e = Editor::default();
    e.command(&ctx, 35);
    for _ in 0..3 {
        frame(&mut e, &ctx, vec![]);
    }
    assert_eq!(e.tools.window, Some(35));
    let report = crate::appearance::font_report(&ctx);
    assert!(report.loaded.iter().all(|font| font.weight == 400));
}
