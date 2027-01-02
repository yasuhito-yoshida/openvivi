use super::*;

#[test]
fn new_document_default_format_does_not_mark_blank_tabs_dirty() {
    let mut editor = Editor::default();
    assert!(!editor.tabs[0].doc.dirty());

    editor.preferences.new_encoding = crate::document::Encoding::Utf8Bom;
    editor.preferences.new_line_ending = settings::NewLineEnding::Crlf;
    editor.add(Document::default());

    assert!(!editor.tabs[editor.active].doc.dirty());
    assert_eq!(
        editor.tabs[editor.active].doc.encoding,
        crate::document::Encoding::Utf8Bom
    );
    assert!(editor.tabs[editor.active].doc.crlf);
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
    assert_eq!(
        e.tabs[0].doc.text,
        "original",
        "resolved={}, error={}, tabs={}, paths={:?}",
        e.browser.resolve(&e.input).display(),
        e.error,
        e.tabs.len(),
        e.tabs.iter().map(|tab| tab.doc.path()).collect::<Vec<_>>()
    );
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
