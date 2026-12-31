use super::Editor;
use eframe::egui::{Context, Event, Id, ImeEvent, Key, TextEdit};
use std::{cell::RefCell, io::Write, sync::LazyLock};

static ENABLED: LazyLock<bool> =
    LazyLock::new(|| std::env::var("OPENVIVI_IME_TRACE").as_deref() == Ok("enabled"));

#[derive(Default)]
struct Trace {
    active: bool,
    follow: u8,
    commit: Option<(String, Option<(Id, usize)>)>,
}
thread_local! { static TRACE: RefCell<Trace> = RefCell::default(); }

#[cfg(windows)]
fn os_ime() -> &'static str {
    type Handle = *mut std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetFocus() -> Handle;
    }
    #[link(name = "imm32")]
    unsafe extern "system" {
        fn ImmGetContext(window: Handle) -> Handle;
        fn ImmGetOpenStatus(context: Handle) -> i32;
        fn ImmReleaseContext(window: Handle, context: Handle) -> i32;
    }
    // Query only the focused window on this UI thread. Release the borrowed HIMC.
    unsafe {
        let window = GetFocus();
        if window.is_null() {
            return "no-focus";
        }
        let context = ImmGetContext(window);
        if context.is_null() {
            return "no-context";
        }
        let open = ImmGetOpenStatus(context);
        ImmReleaseContext(window, context);
        if open != 0 { "open" } else { "closed" }
    }
}
#[cfg(not(windows))]
fn os_ime() -> &'static str {
    "unknown"
}

fn events(ctx: &Context) -> String {
    ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                Event::Ime(ImeEvent::Enabled) => Some("Enabled".into()),
                Event::Ime(ImeEvent::Disabled) => Some("Disabled".into()),
                Event::Ime(ImeEvent::Preedit(s)) => Some(format!("Preedit({})", s.chars().count())),
                Event::Ime(ImeEvent::Commit(s)) => Some(format!("Commit({})", s.chars().count())),
                Event::Text(s) => Some(format!("Text({})", s.chars().count())),
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    ..
                } => Some("Enter".into()),
                Event::PointerButton { pressed, .. } => Some(format!("Pointer({pressed})")),
                Event::WindowFocused(b) => Some(format!("Window({b})")),
                _ => None,
            })
            .collect::<Vec<String>>()
            .join(",")
    })
}

pub(super) fn log(ctx: &Context, msg: std::fmt::Arguments<'_>) {
    if *ENABLED && TRACE.with_borrow(|t| t.active) {
        let _ = writeln!(
            std::io::stderr().lock(),
            "[IME] pass={} {:.3} {msg} focus={:?}",
            ctx.cumulative_pass_nr(),
            ctx.input(|i| i.time),
            ctx.memory(|m| m.focused())
        );
    }
}

pub(super) fn field(ctx: &Context, stage: &str, id: Id, text: &str) {
    if !*ENABLED || !TRACE.with_borrow(|t| t.active) {
        return;
    }
    let selection = TextEdit::load_state(ctx, id)
        .and_then(|s| s.cursor.char_range())
        .map(|r| (r.primary.index, r.secondary.index));
    let focused = ctx.memory(|m| m.has_focus(id));
    let matched = TRACE.with_borrow_mut(|t| {
        let (word, anchor) = t.commit.as_mut()?;
        if focused
            && stage.ends_with(".before")
            && ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, Event::Ime(ImeEvent::Commit(_))))
            })
        {
            let (a, b) = selection?;
            // The chat filter can remove a provisional key before TextEdit
            // clamps its saved cursor to the shortened buffer.
            *anchor = Some((id, a.min(b).min(text.chars().count())));
        }
        let (owner, start) = (*anchor)?;
        (owner == id).then(|| {
            text.chars()
                .skip(start)
                .take(word.chars().count())
                .eq(word.chars())
        })
    });
    log(
        ctx,
        format_args!(
            "{stage} id={id:?} focused={focused} len={} selection={selection:?} commit_match={matched:?} events=[{}]",
            text.chars().count(),
            events(ctx)
        ),
    );
}

impl Editor {
    pub(super) fn ime_trace_start(&self, ctx: &Context) {
        if !*ENABLED {
            return;
        }
        let received = events(ctx);
        let follow = TRACE.with_borrow_mut(|t| {
            t.active = !received.is_empty() || t.follow > 0;
            let follow = t.follow;
            t.follow = t.follow.saturating_sub(1);
            if let Some(word) = ctx.input(|i| {
                i.events.iter().rev().find_map(|e| match e {
                    Event::Ime(ImeEvent::Commit(s)) if !s.is_empty() => Some(s.clone()),
                    _ => None,
                })
            }) {
                t.commit = Some((word, None));
                t.follow = 5;
            }
            follow
        });
        if TRACE.with_borrow(|t| t.active) {
            log(
                ctx,
                format_args!(
                    "receive=[{received}] follow={follow} os={} pane={} flag={}",
                    os_ime(),
                    self.agent.open,
                    self.agent.input_focused
                ),
            );
        }
    }

    pub(super) fn ime_trace_end(&self, ctx: &Context) {
        if !*ENABLED || !TRACE.with_borrow(|t| t.active) {
            return;
        }
        field(
            ctx,
            "chat.end",
            Id::new("codex-instruction"),
            &self.agent.input,
        );
        log(
            ctx,
            format_args!(
                "end platform_ime={} flag={} os={}",
                ctx.output(|o| o.ime.is_some()),
                self.agent.input_focused,
                os_ime()
            ),
        );
        TRACE.with_borrow_mut(|t| {
            if t.follow > 0 {
                ctx.request_repaint();
            } else {
                t.commit = None;
            }
            t.active = false;
        });
    }
}
