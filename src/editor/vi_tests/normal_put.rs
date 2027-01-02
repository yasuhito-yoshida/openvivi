use super::*;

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
    e.ex_register = Some(super::super::Register {
        text: "old\n".into(),
        kind: super::super::RegisterKind::Line,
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
    e.ex_register = Some(super::super::Register {
        text: "keep\n".into(),
        kind: super::super::RegisterKind::Line,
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
    readonly.ex_register = Some(super::super::Register {
        text: "keep".into(),
        kind: super::super::RegisterKind::Character,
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
