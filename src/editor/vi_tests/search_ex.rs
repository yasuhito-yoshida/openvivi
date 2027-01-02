use super::*;

#[test]
fn incremental_search_s1_s3() {
    let (mut e, ctx) = normal(SOURCE, 0);
    text(&mut e, &ctx, "/");
    text(&mut e, &ctx, "foo");
    assert_eq!(e.tabs[0].edit.selection, 4..7);
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(e.tabs[0].edit.selection, 4..7);
    text(&mut e, &ctx, "n");
    assert_eq!(e.tabs[0].edit.selection, 12..15);
    text(&mut e, &ctx, "N");
    assert_eq!(e.tabs[0].edit.selection, 4..7);
    text(&mut e, &ctx, "?bar");
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(e.tabs[0].edit.selection, 8..11);
    text(&mut e, &ctx, "/foo");
    escape(&mut e, &ctx);
    assert_eq!(e.tabs[0].edit.selection, 8..11);
    assert_eq!(e.tabs[0].doc.text, SOURCE);
}

#[test]
fn substitutions_r1_r8() {
    for (command, expected, at) in [
        ("s/foo/AA/", "AA foo\nbar foo\nfoo foo", 0),
        ("%s/foo/X/", "X foo\nbar X\nX foo", 12),
        ("%s/foo/X/g", "X X\nbar X\nX X", 10),
        ("2,3s/foo/3+4/ge", "foo foo\nbar 7\n7 7", 14),
        ("%s/^foo/[&]/g", "[foo] foo\nbar foo\n[foo] foo", 18),
        ("g/^foo/s/foo/Z/g", "Z Z\nbar foo\nZ Z", 12),
    ] {
        let (mut e, ctx) = normal(SOURCE, 4);
        e.ex(&ctx, command).unwrap();
        assert_eq!(e.tabs[0].doc.text, expected, "{command}");
        assert_eq!(e.tabs[0].edit.selection, at..at, "cursor {command}");
        e.tabs[0].history(&ctx, false);
        assert_eq!(e.tabs[0].doc.text, SOURCE);
    }
    let (mut e, ctx) = normal(SOURCE, 19);
    e.ex(&ctx, "%s/NO_HIT/X/g").unwrap();
    assert_eq!(e.tabs[0].edit.selection, 19..19);
    e.ex(&ctx, "%s/foo/X/gc").unwrap();
    text(&mut e, &ctx, "n");
    assert_eq!(e.tabs[0].edit.selection, 12..15);
    text(&mut e, &ctx, "y");
    escape(&mut e, &ctx);
    assert_eq!(e.tabs[0].doc.text, "foo foo\nbar X\nfoo foo");
    e.tabs[0].history(&ctx, false);
    assert_eq!(e.tabs[0].doc.text, SOURCE);
}

#[test]
fn ex_input_history_and_protection() {
    let (mut e, ctx) = normal(SOURCE, 0);
    text(&mut e, &ctx, ":%s/foo/X/g");
    escape(&mut e, &ctx);
    assert_eq!(e.tabs[0].doc.text, SOURCE);
    text(&mut e, &ctx, ":%s/foo/X/g");
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(e.tabs[0].doc.text, "X X\nbar X\nX X");
    text(&mut e, &ctx, ":%");
    frame(&mut e, &ctx, vec![key(Key::ArrowUp, Modifiers::NONE)]);
    assert_eq!(e.vi.line.as_ref().unwrap().text, "%s/foo/X/g");
    escape(&mut e, &ctx);
    e.add(Document::default());
    e.tabs[1].mode = Mode::Normal;
    e.tabs[1].doc.text = "keep".into();
    assert!(e.ex(&ctx, "q").is_err());
    assert!(e.ex(&ctx, "wq /nonexistent-openvivi/fail.txt").is_err());
    assert_eq!(e.tabs.len(), 2);
    e.ex(&ctx, "q!").unwrap();
    assert_eq!(e.tabs.len(), 1);
    assert!(e.tabs[0].doc.text.starts_with('X'));
    e.tabs[0].edit.readonly = true;
    assert!(e.ex(&ctx, "%s/X/Z/g").is_err());
}

#[test]
fn ctrl_colon_and_romaji() {
    let (mut e, ctx) = normal("にほん ニホン nihon", 0);
    text(&mut e, &ctx, "g/nihon");
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(e.tabs[0].edit.selection, 10..19);
    text(&mut e, &ctx, "i");
    frame(&mut e, &ctx, vec![key(Key::Semicolon, Modifiers::CTRL)]);
    assert!(e.vi.line.is_some());
    escape(&mut e, &ctx);
    assert_eq!(e.tabs[0].mode, Mode::Normal);
}

#[test]
fn batched_insert_and_escape() {
    let (mut e, ctx) = normal("abc", 1);
    frame(
        &mut e,
        &ctx,
        vec![Event::Text("aX".into()), key(Key::Escape, Modifiers::NONE)],
    );
    assert_eq!(e.tabs[0].doc.text, "abXc");
    assert_eq!(e.tabs[0].edit.selection, 2..2);
    text(&mut e, &ctx, "u");
    assert_eq!(e.tabs[0].doc.text, "abc");
}

#[test]
fn ex_save_keeps_crlf_and_write_failure_keeps_tabs() {
    let root = std::env::temp_dir().join(format!("openvivi-ex-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let file = root.join("日本 語.txt");
    std::fs::write(&file, "foo\r\nfoo").unwrap();
    let mut e = Editor::default();
    let ctx = Context::default();
    e.open(file.clone());
    e.ex(&ctx, "%s/foo/日\\n本/g").unwrap();
    e.ex(&ctx, "w").unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "日\r\n本\r\n日\r\n本"
    );
    e.ex(&ctx, "set ff=unix").unwrap();
    assert!(e.tabs[0].doc.dirty());
    e.ex(&ctx, "w").unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "日\n本\n日\n本");
    e.add(Document::default());
    e.tabs[1].doc.text = "keep".into();
    assert!(e.ex(&ctx, &format!("w \"{}\"", file.display())).is_err());
    assert!(
        e.ex(
            &ctx,
            &format!("wq \"{}\"", root.join("absent/file").display())
        )
        .is_err()
    );
    assert_eq!(e.tabs.len(), 2);
    let target = root.join("new name.txt");
    e.ex(&ctx, &format!("w \"{}\"", target.display())).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
    std::fs::remove_file(target).unwrap();
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn ex_set_number_commands_support_vim_abbreviations_and_preserve_state_on_error() {
    let (mut e, ctx) = normal("one\ntwo", 0);
    let original = e.tabs[0].doc.text.clone();
    let undo_len = e.tabs[0].edit.undo.len();

    assert!(e.ex(&ctx, "se nu").is_ok());
    assert!(e.tabs[0].show_line_numbers.0);
    assert!(e.ex(&ctx, "set nonu").is_ok());
    assert!(!e.tabs[0].show_line_numbers.0);
    assert!(e.ex(&ctx, "set invnumber").is_ok());
    assert!(e.tabs[0].show_line_numbers.0);
    assert!(e.ex(&ctx, "se number!").is_ok());
    assert!(!e.tabs[0].show_line_numbers.0);
    assert!(e.ex(&ctx, "set nu?").is_ok());
    assert_eq!(e.error, "nonumber");
    assert!(e.ex(&ctx, "set number?").is_ok());
    assert_eq!(e.error, "nonumber");

    e.tabs[0].edit.readonly = true;
    assert!(e.ex(&ctx, "se nu").is_ok());
    assert!(e.tabs[0].show_line_numbers.0);
    e.tabs[0].edit.readonly = false;
    e.tabs[0].edit.table = true;
    assert!(e.ex(&ctx, "set nonumber").is_ok());
    assert!(!e.tabs[0].show_line_numbers.0);

    assert!(e.ex(&ctx, "se nu bogus").is_err());
    assert!(e.ex(&ctx, "set relativenumber").is_err());
    assert!(!e.tabs[0].show_line_numbers.0);
    assert_eq!(e.tabs[0].doc.text, original);
    assert_eq!(e.tabs[0].edit.undo.len(), undo_len);

    e.add(Document::default());
    assert!(e.tabs[1].show_line_numbers.0);
    assert!(!e.tabs[0].show_line_numbers.0);
}

#[test]
fn line_number_option_changes_the_rendered_gutter() {
    let (mut e, ctx) = normal("one\ntwo", 0);
    let draw = |e: &mut Editor| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 600.))),
                ..Default::default()
            },
            |ctx| e.draw(ctx),
        )
    };
    let has_first_row_number = |out: &FullOutput| {
        out.shapes.iter().any(|shape| match &shape.shape {
            Shape::Text(text) => text.galley.job.text == "1" && (80.0..170.0).contains(&text.pos.x),
            _ => false,
        })
    };

    assert!(has_first_row_number(&draw(&mut e)));
    text(&mut e, &ctx, ":se nonu");
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    assert!(!has_first_row_number(&draw(&mut e)));
}

#[test]
fn command_editing_filter_history_and_gui_search() {
    let (mut e, ctx) = normal("foo foobar foo", 0);
    text(&mut e, &ctx, "*");
    assert_eq!(e.tabs[0].edit.selection, 11..14);
    e.command(&ctx, 16);
    frame(&mut e, &ctx, vec![]);
    assert!(e.error.is_empty());
    assert_eq!(e.tabs[0].edit.selection, 0..3);
    text(&mut e, &ctx, ":set nomagic");
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    assert!(!e.vi.magic);
    text(&mut e, &ctx, ":s/\\(foo\\)/[\\1]/");
    frame(&mut e, &ctx, vec![key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(e.tabs[0].doc.text, "[foo] foobar foo");
    text(&mut e, &ctx, ":s");
    frame(&mut e, &ctx, vec![key(Key::ArrowUp, Modifiers::NONE)]);
    assert_eq!(e.vi.line.as_ref().unwrap().text, "s/\\(foo\\)/[\\1]/");
    escape(&mut e, &ctx);
    assert!(!e.vi.magic);
    assert!(e.ex(&ctx, "qa unexpected").is_err());
}

#[test]
fn readonly_and_input_cancellation() {
    let (mut e, ctx) = normal("abc", 1);
    e.tabs[0].edit.readonly = true;
    for command in ["i", "a", "I", "A", "o", "O", "x"] {
        text(&mut e, &ctx, command);
        assert_eq!(e.tabs[0].doc.text, "abc");
        assert_eq!(e.tabs[0].mode, Mode::Normal);
    }
    e.tabs[0].edit.readonly = false;
    e.tabs[0].last_scroll = vec2(50., 60.);
    text(&mut e, &ctx, "/no_match");
    frame(&mut e, &ctx, vec![key(Key::C, Modifiers::CTRL)]);
    assert!(e.vi.line.is_none());
    assert_eq!(e.tabs[0].edit.selection, 1..1);
    e.tabs[0].mode = Mode::Insert;
    frame(
        &mut e,
        &ctx,
        vec![
            key(Key::Semicolon, Modifiers::CTRL),
            Event::Text(":".into()),
        ],
    );
    assert_eq!(e.vi.line.as_ref().unwrap().text, "");
    escape(&mut e, &ctx);
}

#[test]
fn confirmed_all_and_regex_options() {
    let (mut e, ctx) = normal(SOURCE, 0);
    e.ex(&ctx, "%s/foo/日本/gc").unwrap();
    for _ in 0..5 {
        text(&mut e, &ctx, "y")
    }
    assert_eq!(e.tabs[0].doc.text, "日本 日本\nbar 日本\n日本 日本");
    e.tabs[0].history(&ctx, false);
    assert_eq!(e.tabs[0].doc.text, SOURCE);
    e.ex(&ctx, "g/^foo/s/foo/Z/g").unwrap();
    assert_eq!(e.error, "4 件置換 / 2 行選別");
    let before = e.tabs[0].doc.text.clone();
    assert!(e.ex(&ctx, "%s/Z/1\\/0/ge").is_err());
    assert_eq!(e.tabs[0].doc.text, before);
    assert!(e.ex(&ctx, "%s/Z/Q/z").is_err());
    assert_eq!(e.tabs[0].doc.text, before);
}
