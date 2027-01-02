use super::*;

#[test]
fn dw_deletes_word_and_following_space_into_character_register() {
    let (mut e, ctx) = normal("one two three", 0);
    text(&mut e, &ctx, "dw");
    assert_eq!(e.tabs[0].doc.text, "two three");
    assert_eq!(register_text(&e), Some("one "));
    assert_eq!(
        e.ex_register.as_ref().map(|r| r.kind),
        Some(super::super::RegisterKind::Character)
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
    e.ex_register = Some(super::super::Register {
        text: "keep".into(),
        kind: super::super::RegisterKind::Character,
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
        Some(super::super::RegisterKind::Line)
    );

    let (mut chars, chars_ctx) = normal("abc\ndef", 1);
    text(&mut chars, &chars_ctx, "d$");
    assert_eq!(chars.tabs[0].doc.text, "a\ndef");
    assert_eq!(register_text(&chars), Some("bc"));
    assert_eq!(
        chars.ex_register.as_ref().map(|r| r.kind),
        Some(super::super::RegisterKind::Character)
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
