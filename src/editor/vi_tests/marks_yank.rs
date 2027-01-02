use super::*;

#[test]
fn startup_is_normal_until_an_insert_command_is_entered() {
    let mut e = Editor::default();
    let ctx = Context::default();
    assert_eq!(e.tabs[0].mode, Mode::Normal);

    text(&mut e, &ctx, "Z");
    assert_eq!(e.tabs[0].doc.text, "");
    assert_eq!(e.tabs[0].mode, Mode::Normal);

    text(&mut e, &ctx, "i");
    assert_eq!(e.tabs[0].mode, Mode::Insert);
    text(&mut e, &ctx, "Z");
    assert_eq!(e.tabs[0].doc.text, "Z");

    for command in ["i", "a", "I", "A", "o", "O"] {
        let mut fresh = Editor::default();
        text(&mut fresh, &ctx, command);
        assert_eq!(fresh.tabs[0].mode, Mode::Insert, "{command}");
    }
}
fn escape(e: &mut Editor, ctx: &Context) {
    frame(e, ctx, vec![key(Key::Escape, Modifiers::NONE)]);
}
pub(super) fn register_text(e: &Editor) -> Option<&str> {
    e.ex_register
        .as_ref()
        .map(|register| register.text.as_str())
}
#[test]
fn insertion_positions_and_undo() {
    for (command, expected) in [
        ('i', "  aXbc"),
        ('a', "  abXc"),
        ('I', "  Xabc"),
        ('A', "  abcX"),
        ('o', "  abc\nX"),
        ('O', "X\n  abc"),
    ] {
        let (mut e, ctx) = normal("  abc", 3);
        text(&mut e, &ctx, &command.to_string());
        text(&mut e, &ctx, "X");
        escape(&mut e, &ctx);
        assert_eq!(e.tabs[0].doc.text, expected, "{command}");
        assert_eq!(e.tabs[0].mode, Mode::Normal);
        text(&mut e, &ctx, "u");
        assert_eq!(e.tabs[0].doc.text, "  abc", "undo {command}");
    }
    let (mut e, ctx) = normal("日a\n", 0);
    text(&mut e, &ctx, "a");
    text(&mut e, &ctx, "本");
    escape(&mut e, &ctx);
    assert_eq!(e.tabs[0].doc.text, "日本a\n");
    assert_eq!(e.tabs[0].edit.selection, 3..3);
    text(&mut e, &ctx, "l");
    assert_eq!(e.tabs[0].edit.selection, 6..6);
    text(&mut e, &ctx, "l");
    assert_eq!(e.tabs[0].edit.selection, 6..6);
}

#[test]
fn local_marks_register_move_and_follow_undoable_edits() {
    let (mut e, ctx) = normal("日本語\n  abc", 3);
    text(&mut e, &ctx, "ma");
    assert_eq!(e.tabs[0].marks.get(&'a'), Some(&3));
    assert_eq!(e.tabs[0].edit.selection, 3..3);
    text(&mut e, &ctx, "0");
    text(&mut e, &ctx, "'a");
    assert_eq!(e.tabs[0].edit.selection, 0..0);
    text(&mut e, &ctx, "`");
    text(&mut e, &ctx, "a");
    assert_eq!(e.tabs[0].edit.selection, 3..3);

    text(&mut e, &ctx, "i");
    text(&mut e, &ctx, "挿");
    escape(&mut e, &ctx);
    assert_eq!(e.tabs[0].marks.get(&'a'), Some(&6));
    text(&mut e, &ctx, "u");
    assert_eq!(e.tabs[0].marks.get(&'a'), Some(&3));
}

#[test]
fn mark_wait_cancel_and_invalid_name_do_not_edit_document() {
    let (mut e, ctx) = normal("abc", 1);
    text(&mut e, &ctx, "m");
    escape(&mut e, &ctx);
    assert!(e.vi.mark_wait.is_none());
    assert_eq!(e.tabs[0].doc.text, "abc");
    text(&mut e, &ctx, "m1");
    assert!(e.vi.mark_wait.is_none());
    assert_eq!(e.tabs[0].doc.text, "abc");
    assert!(e.tabs[0].marks.is_empty());
}

#[test]
fn marks_are_tab_local_and_insert_mode_m_is_text() {
    let (mut e, ctx) = normal("abc", 1);
    text(&mut e, &ctx, "ma");
    e.add(crate::document::Document::default());
    e.tabs[e.active].mode = Mode::Normal;
    e.tabs[e.active].doc.text = "xyz".into();
    e.tabs[e.active].select(&ctx, 1..1);
    text(&mut e, &ctx, "'a");
    assert!(e.vi.mark_wait.is_none());
    assert_eq!(e.tabs[e.active].doc.text, "xyz");
    assert!(e.error.contains("登録されていません"));

    e.tabs[e.active].mode = Mode::Insert;
    frame(&mut e, &ctx, vec![Event::Text("m".into())]);
    assert_eq!(e.tabs[e.active].doc.text, "xmyz");
}

#[test]
fn uppercase_file_mark_switches_to_existing_tab() {
    let path = std::env::temp_dir().join(format!("openvivi-mark-{}.txt", std::process::id()));
    std::fs::write(&path, "one\ntwo\n").unwrap();
    let mut e = Editor::default();
    let ctx = Context::default();
    e.open(path.clone());
    e.tabs[e.active].mode = Mode::Normal;
    e.tabs[e.active].select(&ctx, 5..5);
    text(&mut e, &ctx, "mA");
    e.add(crate::document::Document::default());
    e.tabs[e.active].mode = Mode::Normal;
    text(&mut e, &ctx, "'A");
    assert_eq!(e.active, 0);
    assert_eq!(e.tabs[e.active].edit.selection, 4..4);
    assert_eq!(e.tabs[e.active].doc.text, "one\ntwo\n");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn ex_yank_mark_range_put_and_undo() {
    let (mut e, ctx) = normal("one\ntwo\nthree", 0);
    text(&mut e, &ctx, "ma");
    e.tabs[0].select(&ctx, 4..4);
    text(&mut e, &ctx, "mb");
    let undo_len = e.tabs[0].edit.undo.len();
    e.ex(&ctx, "'a,'byank").unwrap();
    assert_eq!(register_text(&e), Some("one\ntwo\n"));
    assert_eq!(e.tabs[0].doc.text, "one\ntwo\nthree");
    assert_eq!(e.tabs[0].edit.undo.len(), undo_len);
    e.ex(&ctx, "'a put").unwrap();
    assert_eq!(e.tabs[0].doc.text, "one\none\ntwo\ntwo\nthree");
    assert_eq!(e.tabs[0].edit.undo.len(), undo_len + 1);
    e.tabs[0].history(&ctx, false);
    assert_eq!(e.tabs[0].doc.text, "one\ntwo\nthree");
    e.tabs[0].history(&ctx, true);
    assert_eq!(e.tabs[0].doc.text, "one\none\ntwo\ntwo\nthree");
}

#[test]
fn ex_yank_put_handles_empty_and_unterminated_documents_and_readonly() {
    let (mut e, ctx) = normal("last", 0);
    e.ex(&ctx, "y").unwrap();
    assert_eq!(register_text(&e), Some("last\n"));
    e.ex(&ctx, "put").unwrap();
    assert_eq!(e.tabs[0].doc.text, "last\nlast\n");

    e.tabs[0].edit.readonly = true;
    e.ex(&ctx, "yank").unwrap();
    let previous = e.tabs[0].doc.text.clone();
    assert!(e.ex(&ctx, "put").is_err());
    assert_eq!(e.tabs[0].doc.text, previous);

    let (mut empty, empty_ctx) = normal("", 0);
    assert!(empty.ex(&empty_ctx, "put").is_err());
    empty.ex_register = Some(super::super::Register {
        text: "日本語\n二行\n".into(),
        kind: super::super::RegisterKind::Line,
    });
    empty.ex(&empty_ctx, "put").unwrap();
    assert_eq!(empty.tabs[0].doc.text, "日本語\n二行\n");
}

#[test]
fn ex_yank_rejects_invalid_ranges_without_changing_register_or_document() {
    let (mut e, ctx) = normal("one\ntwo", 0);
    e.ex_register = Some(super::super::Register {
        text: "old\n".into(),
        kind: super::super::RegisterKind::Line,
    });
    assert!(e.ex(&ctx, "'b,'ayank").is_err());
    assert_eq!(register_text(&e), Some("old\n"));
    assert_eq!(e.tabs[0].doc.text, "one\ntwo");
    assert!(e.ex(&ctx, "'a,'byank").is_err());
    assert_eq!(register_text(&e), Some("old\n"));
}

#[test]
fn mark_range_with_omitted_end_yanks_through_current_and_normal_p_pastes() {
    let (mut e, ctx) = normal("one\ntwo\nthree", 0);
    text(&mut e, &ctx, "mm");
    e.tabs[0].select(&ctx, 8..8);
    assert!(e.ex(&ctx, "'m,y").is_ok());
    assert_eq!(register_text(&e), Some("one\ntwo\nthree\n"));
    text(&mut e, &ctx, "p");
    assert_eq!(e.tabs[0].doc.text, "one\ntwo\nthree\none\ntwo\nthree\n");
}
