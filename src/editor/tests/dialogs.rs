use super::*;

#[test]
fn open_request_dispatches_to_the_target_picker_and_keeps_cancelled_state() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("openvivi-picker-route-{nonce}"));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("selected.txt");
    std::fs::write(&path, "picked through native route").unwrap();
    let ctx = Context::default();
    let mut editor = Editor::default();
    editor.tabs[0].doc.text = "keep on cancel".into();
    let picker_called = std::rc::Rc::new(std::cell::Cell::new(false));
    let picker_called_in_callback = picker_called.clone();
    let selected_path = path.clone();

    editor.open_picker_override = Some(Box::new(move |_| {
        picker_called_in_callback.set(true);
        Ok(Some(selected_path))
    }));
    editor.command(&ctx, 2);

    if cfg!(target_os = "windows") {
        assert!(
            picker_called.get(),
            "Windows must call the native picker provider"
        );
        assert_eq!(
            editor.tabs.last().unwrap().doc.text,
            "picked through native route"
        );
        assert!(editor.dialog.is_none());
        let previous_tabs = editor.tabs.len();
        let previous_text = editor.tabs.last().unwrap().doc.text.clone();
        editor.open_picker_override = Some(Box::new(|_| Ok(None)));
        editor.command(&ctx, 2);
        assert_eq!(editor.tabs.len(), previous_tabs, "cancel must keep tabs");
        assert_eq!(
            editor.tabs.last().unwrap().doc.text,
            previous_text,
            "cancel must keep the current document"
        );
    } else {
        assert!(
            !picker_called.get(),
            "Linux must use the built-in file browser"
        );
        assert_eq!(editor.tabs[0].doc.text, "keep on cancel");
        assert!(matches!(editor.dialog, Some(Action::Open)));
    }

    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(root).unwrap();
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
        e.ask(Action::Open);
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
fn dialog_can_resize_and_reopens_centered_at_default_size() {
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
    let resize_start = moved.right_bottom() - vec2(3., 3.);
    draw(
        &mut e,
        vec![
            Event::PointerMoved(resize_start),
            Event::PointerButton {
                pos: resize_start,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let resize_end = resize_start - vec2(80., 60.);
    draw(&mut e, vec![Event::PointerMoved(resize_end)]);
    draw(
        &mut e,
        vec![Event::PointerButton {
            pos: resize_end,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
    );
    let resized = draw(&mut e, vec![]).unwrap();
    assert!(resized.width() < initial.width() - 30., "{resized:?}");
    assert!(resized.height() < initial.height() - 20., "{resized:?}");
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
fn file_dialog_filter_row_has_compact_bottom_spacing() {
    let ctx = Context::default();
    crate::appearance::configure(&ctx);
    let mut e = Editor::default();
    e.ask(Action::Open);
    let mut measured_gap = None;
    for _ in 0..4 {
        let mut rect = None;
        let output = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1100., 760.))),
                ..Default::default()
            },
            |ctx| rect = e.show_dialog(ctx),
        );
        let rect = rect.unwrap();
        if let Some(text) = output.shapes.iter().find_map(|shape| match &shape.shape {
            eframe::egui::epaint::Shape::Text(text) if text.galley.job.text == "キャンセル" => {
                Some(text)
            }
            _ => None,
        }) {
            measured_gap = Some(rect.bottom() - text.pos.y - text.galley.size().y);
        }
    }
    let gap = measured_gap.expect("cancel button is rendered");
    assert!(gap <= 30., "unexpected blank area below filter row: {gap}");
}

#[test]
fn file_dialog_actions_remain_visible_in_short_resized_window() {
    let root = std::env::temp_dir().join(format!("openvivi-dialog-footer-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    for index in 0..40 {
        std::fs::write(root.join(format!("item-{index:02}.txt")), "test").unwrap();
    }
    let ctx = Context::default();
    crate::appearance::configure(&ctx);
    let mut e = Editor::default();
    e.browser.navigate(root.clone()).unwrap();
    e.ask(Action::Open);
    let mut dialog_rect = None;
    let mut action_bottoms = None;
    for _ in 0..5 {
        let output = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1600., 400.))),
                ..Default::default()
            },
            |ctx| dialog_rect = e.show_dialog(ctx),
        );
        let mut buttons = output.shapes.iter().filter_map(|shape| match &shape.shape {
            eframe::egui::epaint::Shape::Text(text)
                if text.galley.job.text == "キャンセル" || text.galley.job.text == "開く" =>
            {
                Some(text.pos.y + text.galley.size().y)
            }
            _ => None,
        });
        let cancel_bottom = buttons.next();
        let open_bottom = buttons.next();
        if let (Some(cancel), Some(open)) = (cancel_bottom, open_bottom) {
            action_bottoms = Some((cancel, open));
        }
    }
    let rect = dialog_rect.unwrap();
    let (cancel_bottom, open_bottom) = action_bottoms.expect("both action buttons are rendered");
    assert!(
        cancel_bottom <= rect.bottom() - 8.,
        "cancel button is clipped: {rect:?}, bottom={cancel_bottom}"
    );
    assert!(
        open_bottom <= rect.bottom() - 8.,
        "open button is clipped: {rect:?}, bottom={open_bottom}"
    );
    std::fs::remove_dir_all(root).unwrap();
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
