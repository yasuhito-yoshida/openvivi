use super::*;

#[test]
fn document_ime_enter_commits_without_newline() {
    use eframe::egui::ImeEvent::*;
    let mut e = Editor::default();
    let ctx = Context::default();
    frame(&mut e, &ctx, vec![]);
    frame(&mut e, &ctx, vec![Event::Text("i".into())]);
    for (reading, candidate) in [("にほん", "日本"), ("ご", "語")] {
        frame(
            &mut e,
            &ctx,
            vec![Event::Ime(Enabled), Event::Ime(Preedit(reading.into()))],
        );
        frame(&mut e, &ctx, vec![Event::Ime(Preedit(candidate.into()))]);
        frame(
            &mut e,
            &ctx,
            vec![
                key(Key::Enter, Modifiers::NONE),
                Event::Ime(Disabled),
                Event::Ime(Commit(candidate.into())),
                Event::Ime(Disabled),
                Event::Ime(Disabled),
            ],
        );
        let mut release = key(Key::Enter, Modifiers::NONE);
        if let Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        frame(&mut e, &ctx, vec![release]);
    }
    assert_eq!(e.tabs[0].doc.text, "日本語");
    for _ in 0..5 {
        frame(&mut e, &ctx, vec![]);
        assert_eq!(e.tabs[0].doc.text, "日本語");
    }
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(e.tabs[0].doc.text, "日本語\n");
}

#[test]
fn codex_toolbar_icon_toggles_pane() {
    use eframe::egui::PointerButton;
    assert_eq!(super::toolbar::NAMES[36], "Codexペイン");
    let ctx = Context::default();
    let mut e = Editor::default();
    let draw = |e: &mut Editor, events| {
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1200., 800.))),
                ..Default::default()
            },
            |ctx| e.toolbar(ctx),
        );
    };
    draw(&mut e, vec![]);
    let pos = pos2(1172., 24.);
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
    assert!(e.agent.open);
}

#[test]
fn view_menu_displays_codex_pane_command() {
    let ctx = Context::default();
    let mut e = Editor::default();
    let _ = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1000., 700.))),
            events: vec![key(Key::V, Modifiers::ALT)],
            ..Default::default()
        },
        |ctx| e.menu_bar(ctx),
    );
    assert!(e.tools.menu.is_some());
    let output = ctx.run(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1000., 700.))),
            ..Default::default()
        },
        |ctx| e.menu_bar(ctx),
    );
    assert!(
        output.shapes.iter().any(|shape| match &shape.shape {
            eframe::egui::epaint::Shape::Text(text) => {
                text.galley.job.text.contains("Codexペイン")
            }
            _ => false,
        }),
        "menu {:?}, labels {:?}",
        e.tools.menu,
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                eframe::egui::epaint::Shape::Text(text) => Some(text.galley.job.text.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    );
}

#[test]
fn ime_body_split_notifications_and_cancel() {
    use eframe::egui::ImeEvent::*;
    let ctx = Context::default();
    let mut e = Editor::default();
    frame(&mut e, &ctx, vec![]);
    frame(&mut e, &ctx, vec![Event::Text("i".into())]);
    frame(&mut e, &ctx, vec![Event::Ime(Preedit("にほん".into()))]);
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    frame(&mut e, &ctx, vec![Event::Ime(Commit("日本".into()))]);
    assert_eq!(e.tabs[0].doc.text, "日本");
    frame(
        &mut e,
        &ctx,
        vec![Event::Ime(Enabled), Event::Ime(Preedit("ご".into()))],
    );
    frame(&mut e, &ctx, vec![Event::Ime(Disabled)]);
    assert_eq!(e.tabs[0].doc.text, "日本");
    frame(
        &mut e,
        &ctx,
        vec![Event::Ime(Disabled), key(Key::Enter, Modifiers::NONE)],
    );
    assert_eq!(e.tabs[0].doc.text, "日本\n");
}

#[test]
fn ime_focus_round_trip() {
    use eframe::egui::{Id, ImeEvent::*, PointerButton};
    let ctx = Context::default();
    let mut e = Editor::default();
    e.agent.open = true;
    let draw = |e: &mut Editor, events| {
        ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1100., 760.))),
                ..Default::default()
            },
            |ctx| e.draw(ctx),
        )
    };
    let click = |e: &mut Editor, pos| {
        let pointer = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let _ = draw(e, vec![Event::PointerMoved(pos), pointer(true)]);
        draw(e, vec![pointer(false)])
    };
    let check_ime = |out: eframe::egui::FullOutput| {
        assert!(out.platform_output.ime.is_some());
        assert!(
            !out.viewport_output
                .values()
                .flat_map(|v| &v.commands)
                .any(|c| matches!(c, ViewportCommand::IMEAllowed(false)))
        );
    };
    let _ = draw(&mut e, vec![]);
    let chat = e.agent.input_rect.unwrap().center();
    let _ = click(&mut e, chat);
    for (first, reading, candidate) in [("n", "にほんご", "日本語"), ("k", "かんじ", "漢字")]
    {
        let _ = draw(
            &mut e,
            vec![Event::Ime(Enabled), Event::Ime(Preedit(first.into()))],
        );
        let _ = draw(&mut e, vec![Event::Ime(Preedit(reading.into()))]);
        let _ = draw(&mut e, vec![Event::Ime(Preedit(candidate.into()))]);
        check_ime(draw(
            &mut e,
            vec![
                key(Key::Enter, Modifiers::NONE),
                Event::Ime(Disabled),
                Event::Ime(Commit(candidate.into())),
                Event::Ime(Disabled),
                Event::Ime(Disabled),
            ],
        ));
    }
    assert_eq!(e.agent.input, "日本語漢字");
    assert!(ctx.memory(|m| m.has_focus(Id::new("codex-instruction"))));
    assert!(e.tabs[0].doc.text.is_empty());
    let _ = draw(&mut e, vec![Event::Text("A".into())]);
    let _ = draw(&mut e, vec![Event::Ime(Preedit("ご".into()))]);
    let _ = draw(&mut e, vec![key(Key::Enter, Modifiers::NONE)]);
    let _ = draw(&mut e, vec![Event::Ime(Commit("語".into()))]);
    assert_eq!(e.agent.input, "日本語漢字A語");
    let _ = draw(
        &mut e,
        vec![Event::Ime(Enabled), Event::Ime(Preedit("取消".into()))],
    );
    let _ = draw(&mut e, vec![Event::Ime(Disabled)]);
    assert_eq!(e.agent.input, "日本語漢字A語");
    check_ime(click(&mut e, pos2(180., 220.)));
    let _ = draw(&mut e, vec![Event::Text("i".into())]);
    check_ime(draw(
        &mut e,
        vec![Event::Ime(Enabled), Event::Ime(Preedit("ご".into()))],
    ));
    check_ime(draw(&mut e, vec![Event::Ime(Commit("語".into()))]));
    assert_eq!(e.tabs[0].doc.text, "語");
    let _ = click(&mut e, chat);
    assert!(e.agent.input_focused);
    e.agent.open = false;
    check_ime(draw(&mut e, vec![]));
    assert!(!e.agent.input_focused);
    assert_eq!(e.agent.input, "日本語漢字A語");
}

#[test]
fn codex_instruction_focus_keeps_text_out_of_document() {
    let ctx = Context::default();
    let mut e = Editor::default();
    e.agent.open = true;
    let frame = |e: &mut Editor, events| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1100., 760.))),
                events,
                ..Default::default()
            },
            |ctx| e.draw(ctx),
        )
    };
    let _ = frame(&mut e, vec![]);
    let pos = e.agent.input_rect.unwrap().center();
    let _ = frame(
        &mut e,
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: eframe::egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let _ = frame(
        &mut e,
        vec![Event::PointerButton {
            pos,
            button: eframe::egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert!(e.agent.input_focused);
    let _ = frame(&mut e, vec![Event::Text("n".into())]);
    assert_eq!(
        e.agent.input, "n",
        "pre-IME key should be visible only provisionally"
    );
    let _ = frame(
        &mut e,
        vec![
            Event::Ime(eframe::egui::ImeEvent::Enabled),
            Event::Ime(eframe::egui::ImeEvent::Preedit("な".into())),
            Event::Ime(eframe::egui::ImeEvent::Commit("内容".into())),
            Event::Text("n".into()),
        ],
    );
    assert!(
        e.agent.input == "内容",
        "IME commit should replace its preceding trigger key: {:?}",
        e.agent.input
    );
    assert_eq!(
        e.agent.input, "内容",
        "focused={}, doc={:?}",
        e.agent.input_focused, e.tabs[e.active].doc.text
    );
    let before_candidate_enter = e.agent.input.clone();
    let _ = frame(
        &mut e,
        vec![
            Event::Ime(eframe::egui::ImeEvent::Enabled),
            Event::Ime(eframe::egui::ImeEvent::Preedit("へんかん".into())),
        ],
    );
    let _ = frame(
        &mut e,
        vec![
            Event::Ime(eframe::egui::ImeEvent::Preedit(String::new())),
            Event::Ime(eframe::egui::ImeEvent::Disabled),
            Event::Key {
                key: Key::Enter,
                physical_key: Some(Key::Enter),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert_eq!(
        e.agent.input.matches('\n').count(),
        before_candidate_enter.matches('\n').count()
    );
    assert_eq!(e.agent.input, before_candidate_enter);
    assert!(e.tabs[e.active].doc.text.is_empty());
}
