use super::*;
use eframe::egui::*;
fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        modifiers,
        physical_key: None,
        pressed: true,
        repeat: false,
    }
}
fn frame(e: &mut Editor, ctx: &Context, events: Vec<Event>) {
    let _ = ctx.run(
        RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 600.))),
            ..Default::default()
        },
        |ctx| e.draw(ctx),
    );
}
fn normal(text: &str, at: usize) -> (Editor, Context) {
    let mut e = Editor::default();
    let ctx = Context::default();
    e.tabs[0].doc.text = text.into();
    e.tabs[0].mode = Mode::Normal;
    frame(&mut e, &ctx, vec![]);
    e.tabs[0].select(&ctx, at..at);
    (e, ctx)
}
fn text(e: &mut Editor, ctx: &Context, s: &str) {
    frame(e, ctx, vec![Event::Text(s.into())]);
}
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
fn register_text(e: &Editor) -> Option<&str> {
    e.ex_register
        .as_ref()
        .map(|register| register.text.as_str())
}
const SOURCE: &str = "foo foo\nbar foo\nfoo foo";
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
    empty.ex_register = Some(super::Register {
        text: "日本語\n二行\n".into(),
        kind: super::RegisterKind::Line,
    });
    empty.ex(&empty_ctx, "put").unwrap();
    assert_eq!(empty.tabs[0].doc.text, "日本語\n二行\n");
}

#[test]
fn ex_yank_rejects_invalid_ranges_without_changing_register_or_document() {
    let (mut e, ctx) = normal("one\ntwo", 0);
    e.ex_register = Some(super::Register {
        text: "old\n".into(),
        kind: super::RegisterKind::Line,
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

#[test]
fn normal_uppercase_p_pastes_shared_ex_register_before_current_line() {
    let (mut e, ctx) = normal("one\ntwo", 0);
    e.ex(&ctx, "yank").unwrap();
    e.tabs[0].select(&ctx, 4..4);
    text(&mut e, &ctx, "P");
    assert_eq!(e.tabs[0].doc.text, "one\none\ntwo");
}

#[test]
fn normal_yy_and_counted_yy_yank_from_current_line_downward() {
    let (mut e, ctx) = normal("one\ntwo\nthree", 4);
    e.ex_register = Some(super::Register {
        text: "old\n".into(),
        kind: super::RegisterKind::Line,
    });
    let cursor = e.tabs[0].edit.selection.clone();
    text(&mut e, &ctx, "yy");
    assert_eq!(register_text(&e), Some("two\n"));
    assert_eq!(e.tabs[0].edit.selection, cursor);
    text(&mut e, &ctx, "2yy");
    assert_eq!(register_text(&e), Some("two\nthree\n"));
    assert_eq!(e.tabs[0].edit.selection, cursor);
}

#[test]
fn normal_p_at_eof_after_trailing_newline_pastes_after_last_line() {
    let (mut e, ctx) = normal("one\ntwo\nthree\n", 0);
    text(&mut e, &ctx, "2yy");
    assert_eq!(register_text(&e), Some("one\ntwo\n"));

    let eof = e.tabs[0].doc.text.len();
    e.tabs[0].select(&ctx, eof..eof);
    text(&mut e, &ctx, "p");

    assert_eq!(e.tabs[0].doc.text, "one\ntwo\nthree\none\ntwo\n");
    assert!(e.error.contains("貼り付けました"));

    let (mut before, before_ctx) = normal("one\ntwo\nthree\n", 0);
    text(&mut before, &before_ctx, "2yy");
    let eof = before.tabs[0].doc.text.len();
    before.tabs[0].select(&before_ctx, eof..eof);
    text(&mut before, &before_ctx, "P");
    assert_eq!(before.tabs[0].doc.text, "one\ntwo\nthree\none\ntwo\n");
    assert!(before.error.contains("貼り付けました"));
}

#[test]
fn counted_yank_rejects_overflow_eof_and_non_y_without_changing_register() {
    let (mut e, ctx) = normal("one\ntwo", 4);
    e.ex_register = Some(super::Register {
        text: "keep\n".into(),
        kind: super::RegisterKind::Line,
    });
    text(&mut e, &ctx, "2yy");
    assert_eq!(register_text(&e), Some("keep\n"));
    assert!(e.error.contains("範囲"));
    text(&mut e, &ctx, "999999999999999999999999999999999999yy");
    assert_eq!(register_text(&e), Some("keep\n"));
    assert!(e.error.contains("数値"));
    text(&mut e, &ctx, "2l");
    assert_eq!(e.tabs[0].doc.text, "one\ntwo");
    assert_eq!(register_text(&e), Some("keep\n"));
}

#[test]
fn counted_x_deletes_unicode_characters_within_the_current_line() {
    let (mut e, ctx) = normal("日abc\nnext", 0);
    text(&mut e, &ctx, "2x");
    assert_eq!(e.tabs[0].doc.text, "bc\nnext");
    assert_eq!(register_text(&e), Some("日a"));
    text(&mut e, &ctx, "u");
    assert_eq!(e.tabs[0].doc.text, "日abc\nnext");
    assert_eq!(register_text(&e), Some("日a"));
    frame(&mut e, &ctx, vec![key(Key::R, Modifiers::CTRL)]);
    assert_eq!(e.tabs[0].doc.text, "bc\nnext");

    let (mut readonly, readonly_ctx) = normal("abc", 0);
    readonly.ex_register = Some(super::Register {
        text: "keep".into(),
        kind: super::RegisterKind::Character,
    });
    readonly.tabs[0].edit.readonly = true;
    text(&mut readonly, &readonly_ctx, "x");
    assert_eq!(readonly.tabs[0].doc.text, "abc");
    assert_eq!(register_text(&readonly), Some("keep"));
}

#[test]
fn character_register_put_uses_character_positions_and_line_register_stays_linewise() {
    let (mut e, ctx) = normal("abcde", 1);
    text(&mut e, &ctx, "xP");
    assert_eq!(e.tabs[0].doc.text, "abcde");

    let (mut after, after_ctx) = normal("abcde", 1);
    text(&mut after, &after_ctx, "xp");
    assert_eq!(after.tabs[0].doc.text, "acbde");

    let (mut repeated, repeated_ctx) = normal("abcde", 1);
    text(&mut repeated, &repeated_ctx, "xP.");
    assert_eq!(repeated.tabs[0].doc.text, "abbcde");

    let (mut lines, lines_ctx) = normal("one\ntwo", 0);
    text(&mut lines, &lines_ctx, "yy");
    text(&mut lines, &lines_ctx, "2p");
    assert_eq!(lines.tabs[0].doc.text, "one\none\none\ntwo");
}

#[test]
fn counted_character_put_repeats_register_and_undoes_as_one_change() {
    let (mut e, ctx) = normal("XYabcd", 0);
    text(&mut e, &ctx, "2x");
    text(&mut e, &ctx, "3p");
    assert_eq!(e.tabs[0].doc.text, "aXYXYXYbcd");
    text(&mut e, &ctx, "u");
    assert_eq!(e.tabs[0].doc.text, "abcd");
}

#[test]
fn dot_repeats_counted_x_and_explicit_dot_count_replaces_previous_count() {
    let (mut e, ctx) = normal("abcdef", 0);
    text(&mut e, &ctx, "2x");
    assert_eq!(e.tabs[0].doc.text, "cdef");
    text(&mut e, &ctx, "3.");
    assert_eq!(e.tabs[0].doc.text, "f");
    text(&mut e, &ctx, "u");
    assert_eq!(e.tabs[0].doc.text, "cdef");
}

#[test]
fn dw_deletes_word_and_following_space_into_character_register() {
    let (mut e, ctx) = normal("one two three", 0);
    text(&mut e, &ctx, "dw");
    assert_eq!(e.tabs[0].doc.text, "two three");
    assert_eq!(register_text(&e), Some("one "));
    assert_eq!(
        e.ex_register.as_ref().map(|r| r.kind),
        Some(super::RegisterKind::Character)
    );
}

#[test]
fn cw_changes_to_word_end_and_undoes_delete_and_insert_together() {
    let (mut e, ctx) = normal("one two", 1);
    text(&mut e, &ctx, "cw");
    assert_eq!(e.tabs[0].doc.text, "o two");
    assert_eq!(e.tabs[0].mode, Mode::Insert);
    text(&mut e, &ctx, "X");
    escape(&mut e, &ctx);
    assert_eq!(e.tabs[0].doc.text, "oX two");
    text(&mut e, &ctx, "u");
    assert_eq!(e.tabs[0].doc.text, "one two");
}

#[test]
fn operator_counts_compose_and_operator_delete_is_one_undo_step() {
    let (mut e, ctx) = normal("a b c d e f g", 0);
    text(&mut e, &ctx, "2d3w");
    assert_eq!(e.tabs[0].doc.text, "g");
    text(&mut e, &ctx, "u");
    assert_eq!(e.tabs[0].doc.text, "a b c d e f g");
}

#[test]
fn operator_wait_cancels_without_edit_or_register_change_and_dot_repeats_dw() {
    let (mut e, ctx) = normal("one two three", 0);
    e.ex_register = Some(super::Register {
        text: "keep".into(),
        kind: super::RegisterKind::Character,
    });
    text(&mut e, &ctx, "d");
    escape(&mut e, &ctx);
    assert_eq!(e.tabs[0].doc.text, "one two three");
    assert_eq!(register_text(&e), Some("keep"));
    text(&mut e, &ctx, "dq");
    assert_eq!(e.tabs[0].doc.text, "one two three");

    text(&mut e, &ctx, "dw.");
    assert_eq!(e.tabs[0].doc.text, "three");
}

#[test]
fn dd_is_linewise_and_dollar_is_characterwise() {
    let (mut lines, lines_ctx) = normal("one\ntwo\nthree\n", 0);
    text(&mut lines, &lines_ctx, "dd");
    assert_eq!(lines.tabs[0].doc.text, "two\nthree\n");
    assert_eq!(register_text(&lines), Some("one\n"));
    assert_eq!(
        lines.ex_register.as_ref().map(|r| r.kind),
        Some(super::RegisterKind::Line)
    );

    let (mut chars, chars_ctx) = normal("abc\ndef", 1);
    text(&mut chars, &chars_ctx, "d$");
    assert_eq!(chars.tabs[0].doc.text, "a\ndef");
    assert_eq!(register_text(&chars), Some("bc"));
    assert_eq!(
        chars.ex_register.as_ref().map(|r| r.kind),
        Some(super::RegisterKind::Character)
    );
}

#[test]
fn cc_preserves_indent_and_groups_insert_with_deletion_for_one_undo() {
    let (mut e, ctx) = normal("  alpha\nbeta\n", 2);
    text(&mut e, &ctx, "cc");
    assert_eq!(e.tabs[0].doc.text, "  \nbeta\n");
    assert_eq!(register_text(&e), Some("  alpha\n"));
    assert_eq!(e.tabs[0].mode, Mode::Insert);
    text(&mut e, &ctx, "X");
    escape(&mut e, &ctx);
    assert_eq!(e.tabs[0].doc.text, "  X\nbeta\n");
    text(&mut e, &ctx, "u");
    assert_eq!(e.tabs[0].doc.text, "  alpha\nbeta\n");
}

#[test]
fn de_db_and_dh_use_word_and_backward_motion_boundaries() {
    let (mut end, end_ctx) = normal("one two", 1);
    text(&mut end, &end_ctx, "de");
    assert_eq!(end.tabs[0].doc.text, "o two");
    assert_eq!(register_text(&end), Some("ne"));

    let (mut back, back_ctx) = normal("one two", 5);
    text(&mut back, &back_ctx, "db");
    assert_eq!(back.tabs[0].doc.text, "one wo");

    let (mut left, left_ctx) = normal("abcd", 2);
    text(&mut left, &left_ctx, "dh");
    assert_eq!(left.tabs[0].doc.text, "acd");
}

#[test]
fn operator_counts_match_both_prefix_orders_and_japanese_word_boundaries() {
    for command in ["2dw", "d2w"] {
        let (mut e, ctx) = normal("a b c d", 0);
        text(&mut e, &ctx, command);
        assert_eq!(e.tabs[0].doc.text, "c d", "{command}");
    }

    let (mut c, ctx) = normal("one two three", 0);
    text(&mut c, &ctx, "c2w");
    assert_eq!(c.tabs[0].doc.text, " three");
    assert_eq!(c.tabs[0].mode, Mode::Insert);

    let (mut jp, jp_ctx) = normal("日本 語", 0);
    text(&mut jp, &jp_ctx, "dw");
    assert_eq!(jp.tabs[0].doc.text, "語");
}

#[test]
fn operator_word_end_does_not_join_lines_and_whitespace_cw_changes_only_space() {
    let (mut punctuation, punctuation_ctx) = normal("word, next", 0);
    text(&mut punctuation, &punctuation_ctx, "dw");
    assert_eq!(punctuation.tabs[0].doc.text, ", next");

    let (mut end, end_ctx) = normal("last\nnext", 0);
    text(&mut end, &end_ctx, "dw");
    assert_eq!(end.tabs[0].doc.text, "\nnext");

    let (mut eof, eof_ctx) = normal("last", 0);
    text(&mut eof, &eof_ctx, "dw");
    assert_eq!(eof.tabs[0].doc.text, "");

    let (mut space, space_ctx) = normal("one  two", 3);
    text(&mut space, &space_ctx, "cw");
    assert_eq!(space.tabs[0].doc.text, "onetwo");
    assert_eq!(space.tabs[0].mode, Mode::Insert);
    text(&mut space, &space_ctx, "X");
    escape(&mut space, &space_ctx);
    assert_eq!(space.tabs[0].doc.text, "oneXtwo");
}

#[test]
fn operators_cover_line_start_left_right_end_and_change_repeat() {
    let (mut start, start_ctx) = normal("abcd", 2);
    text(&mut start, &start_ctx, "d0");
    assert_eq!(start.tabs[0].doc.text, "cd");

    let (mut right, right_ctx) = normal("abcd", 1);
    text(&mut right, &right_ctx, "dl");
    assert_eq!(right.tabs[0].doc.text, "acd");

    let (mut left, left_ctx) = normal("abcd", 2);
    text(&mut left, &left_ctx, "ch");
    assert_eq!(left.tabs[0].doc.text, "acd");
    assert_eq!(left.tabs[0].mode, Mode::Insert);
    text(&mut left, &left_ctx, "X");
    escape(&mut left, &left_ctx);
    text(&mut left, &left_ctx, "iZ");
    escape(&mut left, &left_ctx);
    text(&mut left, &left_ctx, ".");
    assert_eq!(left.tabs[0].doc.text, "XZXcd");
    text(&mut left, &left_ctx, "u");
    assert_eq!(left.tabs[0].doc.text, "aZXcd");

    let (mut end, end_ctx) = normal("abcd\nnext", 1);
    text(&mut end, &end_ctx, "c$");
    assert_eq!(end.tabs[0].doc.text, "a\nnext");
    assert_eq!(end.tabs[0].mode, Mode::Insert);
}

#[test]
fn operators_are_rejected_in_readonly_or_table_mode_without_waiting() {
    for table in [false, true] {
        let (mut e, ctx) = normal("one two", 0);
        e.tabs[0].edit.readonly = !table;
        e.tabs[0].edit.table = table;
        text(&mut e, &ctx, "dw");
        assert_eq!(e.tabs[0].doc.text, "one two");
        assert!(e.error.contains("変更できません"));
        assert!(e.vi.operator_wait.is_none());
    }
}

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
