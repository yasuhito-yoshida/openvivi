use super::*;
use std::fs;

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
        assert_eq!(resize_direction(pos, rect, 14.), Some(expected));
    }
    assert_eq!(resize_direction(pos2(400., 300.), rect, 14.), None);
}

#[test]
fn failed_open_preserves_edits() {
    let mut e = Editor::default();
    e.tabs[e.active].doc.text = "編集".into();
    e.open(PathBuf::new());
    assert_eq!(e.tabs[e.active].doc.text, "編集");
    assert!(e.tabs[e.active].doc.dirty());
    assert!(!e.error.is_empty())
}
#[test]
fn round_trip() {
    let p = std::env::temp_dir().join(format!("openvivi-{}.txt", std::process::id()));
    fs::File::create_new(&p).unwrap();
    let mut e = Editor::default();
    e.tabs[e.active].doc.text = "日本語\nabc".into();
    e.write(p.clone());
    assert!(!e.tabs[e.active].doc.dirty());
    let mut e = Editor::default();
    e.open(p.clone());
    assert_eq!(e.tabs[e.active].doc.text, "日本語\nabc");
    fs::remove_file(p).unwrap()
}

#[test]
fn new_preserves_unsaved_changes() {
    let mut e = Editor::default();
    e.tabs[e.active].doc.text = "保持".into();
    e.request(Action::New, &Context::default());
    assert_eq!(e.tabs.len(), 2);
    assert!(e.tabs[e.active].doc.text.is_empty());
    e.switch(0);
    assert_eq!(e.tabs[e.active].doc.text, "保持");
    assert!(e.tabs[e.active].doc.dirty());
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
fn multiple_files_reuse_and_save_all() {
    let dir = std::env::temp_dir().join(format!("openvivi-tabs-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let a = dir.join("文書.txt");
    let b = dir.join("B.txt");
    fs::write(&a, "A").unwrap();
    fs::write(&b, "B").unwrap();
    let mut e = Editor::default();
    e.open(a.clone());
    e.tabs[0].doc.text.push('1');
    e.open(b.clone());
    e.tabs[1].doc.text.push('2');
    e.open(dir.join("./文書.txt"));
    assert_eq!(e.tabs.len(), 2);
    assert_eq!(e.active, 0);
    assert_eq!(e.tabs[0].doc.text, "A1");
    e.write(b.clone());
    assert!(!e.error.is_empty());
    assert_eq!(fs::read_to_string(&b).unwrap(), "B");
    e.save_all();
    assert_eq!(fs::read_to_string(&a).unwrap(), "A1");
    assert_eq!(fs::read_to_string(&b).unwrap(), "B2");
    e.remove_active();
    assert_eq!(e.tabs[0].doc.text, "B2");
    e.remove_active();
    assert_eq!(e.tabs.len(), 1);
    assert!(e.tabs[0].doc.path().is_none());
    fs::remove_file(a).unwrap();
    fs::remove_file(b).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn close_confirmation_and_tab_shortcuts() {
    use eframe::egui::{Event, Key, Modifiers, RawInput};
    let ctx = Context::default();
    let mut e = Editor::default();
    e.tabs[0].doc.text = "保持".into();
    e.add(Document::default());
    let mut press = |key| {
        let input = RawInput {
            events: vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            e.tab_keys(ctx);
        });
    };
    press(Key::Tab);
    press(Key::W);
    assert_eq!(e.active, 0);
    assert!(e.dialog == Some(Action::Close));
    assert_eq!(e.tabs.len(), 2);
    assert_eq!(e.tabs[0].doc.text, "保持");
}

use eframe::egui::{Event, Key, Modifiers, RawInput, Rect, pos2, vec2};
fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}
fn frame(e: &mut Editor, ctx: &Context, events: Vec<Event>) {
    let input = RawInput {
        events,
        screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1050., 600.))),
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| e.draw(ctx));
}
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
    for id in [2, 15, 18, 19, 32, 33, 35, 36] {
        e.command(&ctx, id);
        frame(&mut e, &ctx, vec![]);
        frame(&mut e, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
        assert!(!e.blocked(), "command {id}");
    }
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
    e.command(&ctx, 2);
    frame(&mut e, &ctx, vec![]);
    frame(&mut e, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(!e.blocked());
}

#[test]
fn browser_open_save_overwrite_and_recent() {
    let root = std::env::temp_dir().join(format!("openvivi-file-dialog-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let existing = root.join("日本 語.txt");
    fs::write(&existing, "original").unwrap();
    let ctx = Context::default();
    let mut e = Editor::default();
    e.request(Action::Open, &ctx);
    e.browser.navigate(root.clone()).unwrap();
    e.input = "日本 語.txt".into();
    e.run(Action::Open, &ctx);
    assert!(e.dialog.is_none());
    assert_eq!(e.tabs[0].doc.text, "original");
    assert_eq!(e.recent.files.len(), 1);
    e.tabs[0].doc.text = "edited".into();
    e.command(&ctx, 100);
    assert_eq!(e.tabs.len(), 1);
    assert_eq!(e.tabs[0].doc.text, "edited");
    e.request(Action::SaveAs, &ctx);
    assert_eq!(e.input, "日本 語.txt");
    e.run(Action::SaveAs, &ctx);
    assert!(e.dialog == Some(Action::Overwrite));
    frame(&mut e, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(e.dialog == Some(Action::SaveAs));
    assert_eq!(fs::read_to_string(&existing).unwrap(), "original");
    assert_eq!(e.input, "日本 語.txt");
    e.input = "other.txt".into();
    e.run(Action::SaveAs, &ctx);
    assert!(e.dialog.is_none());
    assert_eq!(
        fs::read_to_string(root.join("other.txt")).unwrap(),
        "edited"
    );
    assert_eq!(e.recent.files.len(), 2);
    e.request(Action::Open, &ctx);
    e.input = "absent.txt".into();
    e.run(Action::Open, &ctx);
    assert!(!e.error.is_empty());
    assert_eq!(e.recent.files.len(), 2);
    assert_eq!(e.tabs[0].doc.text, "edited");
    frame(&mut e, &ctx, vec![key(Key::Escape, Modifiers::NONE)]);
    e.command(&ctx, 44);
    assert!(e.recent.files.is_empty());
    fs::remove_file(existing).unwrap();
    fs::remove_file(root.join("other.txt")).unwrap();
    fs::remove_dir(root).unwrap();
}
#[test]
fn recent_menu_keyboard_dispatch() {
    let root =
        std::env::temp_dir().join(format!("openvivi-recent-menu-{}.txt", std::process::id()));
    fs::write(&root, "file").unwrap();
    let ctx = Context::default();
    let mut e = Editor::default();
    e.open(root.clone());
    e.add(Document::default());
    frame(&mut e, &ctx, vec![]);
    frame(&mut e, &ctx, vec![key(Key::F10, Modifiers::NONE)]);
    // Open the recent-files submenu, then select its first file.
    for _ in 0..8 {
        frame(&mut e, &ctx, vec![key(Key::ArrowDown, Modifiers::NONE)]);
    }
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    assert!(e.tools.file_list == Some(super::file_menu::FileList::Recent));
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(e.active, 0);
    assert_eq!(e.tabs.len(), 2);
    fs::remove_file(&root).unwrap();
    e.command(&ctx, 44);
    assert!(e.recent.files.is_empty());
}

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

#[test]
fn file_dialog_geometry_stays_stable() {
    for (width, size) in [(1600., 16.), (1600., 24.), (360., 16.), (360., 24.)] {
        let ctx = Context::default();
        crate::appearance::configure(&ctx);
        ctx.style_mut(|style| {
            for kind in [
                eframe::egui::TextStyle::Body,
                eframe::egui::TextStyle::Button,
            ] {
                style
                    .text_styles
                    .insert(kind, eframe::egui::FontId::proportional(size));
            }
        });
        let mut e = Editor::default();
        e.request(Action::Open, &ctx);
        let mut samples = Vec::new();
        for n in 0..121 {
            let mut geometry = None;
            let _ = ctx.run(
                RawInput {
                    time: Some(n as f64 / 60.),
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(width, 900.))),
                    ..Default::default()
                },
                |ctx| geometry = e.show_dialog(ctx),
            );
            samples.push(geometry.unwrap());
        }
        let a = samples[2];
        let b = samples[120];
        assert!(
            (a.width() - b.width()).abs() <= 1.,
            "width {width} font {size}: {a:?} -> {b:?}"
        );
        assert!(
            (a.left() - b.left()).abs() <= 1.,
            "position {width} font {size}: {a:?} -> {b:?}"
        );
        assert!(
            b.width() <= 1200_f32.min(width - 32.) + 1.,
            "bounds {width} font {size}: {b:?}"
        );
        assert!(
            b.left() >= 15. && b.right() <= width - 15.,
            "screen {width} font {size}: {b:?}"
        );
    }
}

#[test]
fn dialog_reopens_centered_with_fixed_size() {
    use eframe::egui::PointerButton;
    let ctx = Context::default();
    crate::appearance::configure(&ctx);
    let mut e = Editor::default();
    e.ask(Action::Open);
    let draw = |e: &mut Editor, events| {
        let mut rect = None;
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1600., 900.))),
                ..Default::default()
            },
            |ctx| rect = e.show_dialog(ctx),
        );
        rect
    };
    for _ in 0..3 {
        draw(&mut e, vec![]);
    }
    let initial = draw(&mut e, vec![]).unwrap();
    let start = initial.left_top() + vec2(120., 16.);
    draw(
        &mut e,
        vec![
            Event::PointerMoved(start),
            Event::PointerButton {
                pos: start,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let end = start + vec2(80., 50.);
    draw(&mut e, vec![Event::PointerMoved(end)]);
    draw(
        &mut e,
        vec![Event::PointerButton {
            pos: end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
    );
    let moved = draw(&mut e, vec![]).unwrap();
    assert!((moved.left() - initial.left()).abs() > 30.);
    assert!((moved.top() - initial.top()).abs() > 20.);
    assert!((moved.width() - initial.width()).abs() <= 1.);
    assert!((moved.height() - initial.height()).abs() <= 1.);
    e.dialog = None;
    draw(&mut e, vec![]);
    e.ask(Action::Open);
    draw(&mut e, vec![]);
    let reopened = draw(&mut e, vec![]).unwrap();
    assert!((initial.center().x - reopened.center().x).abs() <= 1.);
    assert!((initial.center().y - reopened.center().y).abs() <= 1.);
    assert!((initial.width() - reopened.width()).abs() <= 1.);
    assert!((initial.height() - reopened.height()).abs() <= 1.);
}

#[test]
fn file_dialog_stays_inside_after_zoom_and_host_resize() {
    for zoom in [1., 1.25, 1.5, 2.] {
        let ctx = Context::default();
        crate::appearance::configure(&ctx);
        ctx.set_zoom_factor(zoom);
        let mut e = Editor::default();
        e.ask(Action::Open);
        let mut last = None;
        for n in 0..100 {
            let width = if n < 40 { 1600. } else { 360. };
            let mut rect = None;
            let mut screen = Rect::NOTHING;
            let _ = ctx.run(
                RawInput {
                    time: Some(n as f64 / 60.),
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(width, 900.))),
                    ..Default::default()
                },
                |ctx| {
                    rect = e.show_dialog(ctx);
                    screen = ctx.screen_rect();
                },
            );
            let rect = rect.unwrap();
            if n == 45 {
                last = Some(rect);
            }
            if n > 45 {
                assert!(
                    (last.unwrap().width() - rect.width()).abs() <= 1.,
                    "zoom {zoom}"
                );
                assert!(
                    rect.left() >= screen.left() + 15. && rect.right() <= screen.right() - 15.,
                    "zoom {zoom} screen {screen:?} rect {rect:?}"
                );
            }
        }
    }
}

#[test]
fn normal_height_file_dialog_keeps_name_and_action_visible() {
    let ctx = Context::default();
    crate::appearance::configure(&ctx);
    let mut e = Editor::default();
    e.ask(Action::Open);
    for step in 0..3 {
        let output = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1100., 760.))),
                ..Default::default()
            },
            |ctx| {
                let _ = e.show_dialog(ctx);
            },
        );
        if step < 2 {
            continue;
        }
        for label in ["ファイル名 / パス", "キャンセル"] {
            assert!(
                output.shapes.iter().any(|s| match &s.shape {
                    eframe::egui::epaint::Shape::Text(t) =>
                        t.galley.job.text == label && s.clip_rect.contains(t.pos),
                    _ => false,
                }),
                "visible control: {label}"
            );
        }
    }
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

#[test]
fn pinned_menu_opens_dirty_tab_and_unpins_without_deleting() {
    let file = std::env::temp_dir().join(format!("openvivi-pinned-tab-{}.md", std::process::id()));
    fs::write(&file, "disk").unwrap();
    let ctx = Context::default();
    let mut e = Editor::default();
    assert!(!e.enabled(47));
    e.open(file.clone());
    e.tabs[0].doc.text = "未保存".into();
    e.command(&ctx, 47);
    assert!(e.recent.is_pinned(&file));
    e.add(Document::default());
    frame(&mut e, &ctx, vec![]);
    frame(&mut e, &ctx, vec![key(Key::F10, Modifiers::NONE)]);
    for _ in 0..9 {
        frame(&mut e, &ctx, vec![key(Key::ArrowDown, Modifiers::NONE)]);
    }
    frame(&mut e, &ctx, vec![key(Key::ArrowRight, Modifiers::NONE)]);
    assert!(e.tools.file_list == Some(super::file_menu::FileList::Pinned));
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(e.active, 0);
    assert_eq!(e.tabs[0].doc.text, "未保存");
    e.command(&ctx, 44);
    assert!(e.recent.files.is_empty());
    assert!(e.recent.is_pinned(&file));
    e.open_file_list(super::file_menu::FileList::Pinned, pos2(330., 60.));
    frame(&mut e, &ctx, vec![key(Key::Delete, Modifiers::NONE)]);
    assert!(e.recent.pinned.is_empty());
    assert_eq!(e.tabs.len(), 2);
    assert!(file.exists());
    fs::remove_file(file).unwrap();
}
#[test]
fn recent_submenu_mouse_and_drawn_entries() {
    use eframe::egui::{PointerButton, epaint::Shape};
    let file = std::env::temp_dir().join(format!(
        "openvivi-visible-recent-{}.txt",
        std::process::id()
    ));
    fs::write(&file, "text").unwrap();
    let ctx = Context::default();
    let mut e = Editor::default();
    e.open(file.clone());
    let draw = |e: &mut Editor, events| {
        ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1300., 900.))),
                ..Default::default()
            },
            |ctx| e.draw(ctx),
        )
    };
    let _ = draw(&mut e, vec![]);
    let _ = draw(&mut e, vec![key(Key::F10, Modifiers::NONE)]);
    let output = draw(&mut e, vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.job.text.contains("最近のファイル ▶") => {
                Some(t.pos + vec2(10., 10.))
            }
            _ => None,
        })
        .expect("recent submenu must be visible");
    for pressed in [true, false] {
        let _ = draw(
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
    assert!(e.tools.file_list == Some(super::file_menu::FileList::Recent));
    let _ = draw(&mut e, vec![]);
    let output = draw(&mut e, vec![]);
    assert!(output.shapes.iter().any(|s|matches!(&s.shape,Shape::Text(t) if t.galley.job.text.contains("openvivi-visible-recent-"))),"recent file must be drawn");
    // Selecting Space pins the highlighted item without closing the submenu.
    let _ = draw(&mut e, vec![key(Key::Space, Modifiers::NONE)]);
    assert!(e.recent.is_pinned(&file));
    fs::remove_file(file).unwrap();
}

#[test]
fn window_title_uses_active_document_name_and_product() {
    let mut e = Editor::default();
    assert_eq!(e.window_title(), "Untitled - OpenViVi");
    e.tabs[e.active]
        .doc
        .set_test_path(PathBuf::from("日本語.txt"));
    assert_eq!(e.window_title(), "日本語.txt - OpenViVi");
    e.add(Document::default());
    assert_eq!(e.window_title(), "Untitled 1 - OpenViVi");
}
