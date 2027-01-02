use super::*;

#[test]
fn markdown_toggle_keeps_document_and_vi_mode() {
    let ctx = Context::default();
    let mut e = Editor::default();
    e.tabs[0].doc.text =
        "# 未保存\n\n**太字** と *斜体*\n\n|名前|値|\n|---|---:|\n|日本語|123|".into();
    e.tabs[0].mode = Mode::Normal;
    frame(&mut e, &ctx, vec![]);
    let before = e.tabs[0].snapshot();
    e.command(&ctx, 42);
    assert!(e.tabs[0].markdown.open);
    assert!(e.checked(42));
    frame(&mut e, &ctx, vec![]);
    assert_eq!(e.tabs[0].snapshot(), before);
    assert_eq!(e.tabs[0].mode, Mode::Normal);
    e.tabs[0].markdown.focused = true;
    frame(&mut e, &ctx, vec![Event::Text("oix".into())]);
    assert_eq!(e.tabs[0].snapshot(), before);
    frame(&mut e, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    assert_eq!(e.tabs[0].mode, Mode::Normal);
    assert!(!e.tabs[0].markdown.focused);
    frame(
        &mut e,
        &ctx,
        vec![key(Key::M, Modifiers::COMMAND | Modifiers::SHIFT)],
    );
    assert!(!e.tabs[0].markdown.open);
    e.ex(&ctx, "md").unwrap();
    e.ex(&ctx, "md").unwrap();
    assert!(e.tabs[0].markdown.open);
    e.add(Document::default());
    assert!(!e.tabs[1].markdown.open);
    e.switch(0);
    assert!(e.tabs[0].markdown.open);
    e.ex(&ctx, "mdclose").unwrap();
    e.ex(&ctx, "mdclose").unwrap();
    assert!(!e.tabs[0].markdown.open);
}

#[test]
fn markdown_small_view_returns_to_editing() {
    let ctx = Context::default();
    crate::appearance::configure(&ctx);
    let mut e = Editor::default();
    e.tabs[0].doc.text = "# タイトル\n\n本文".into();
    e.tabs[0].mode = Mode::Normal;
    e.command(&ctx, 42);
    let draw = |e: &mut Editor, events| {
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(360., 540.))),
                ..Default::default()
            },
            |ctx| e.draw(ctx),
        );
    };
    draw(&mut e, vec![]);
    draw(&mut e, vec![Event::Text("o".into())]);
    assert_eq!(e.tabs[0].doc.text, "# タイトル\n\n本文");
    draw(&mut e, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(!e.tabs[0].markdown.small_preview);
    assert_eq!(e.tabs[0].mode, Mode::Normal);
}

#[test]
fn markdown_toolbar_icon_and_view_menu() {
    use eframe::egui::PointerButton;
    let ctx = Context::default();
    let mut e = Editor::default();
    let draw = |e: &mut Editor, events| {
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1700., 800.))),
                ..Default::default()
            },
            |ctx| e.draw(ctx),
        );
    };
    draw(&mut e, vec![]);
    let pos = pos2(1572., 100.);
    for pressed in [true, false] {
        draw(
            &mut e,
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
    assert!(e.tabs[0].markdown.open);
    draw(&mut e, vec![key(Key::V, Modifiers::ALT)]);
    assert_eq!(e.tools.menu, Some(3));
    // The table command is disabled during Markdown display, so the preview is selected.
    draw(&mut e, vec![key(Key::Enter, Modifiers::NONE)]);
    assert!(!e.tabs[0].markdown.open);
}
