use super::*;
use eframe::egui::*;
pub(super) fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        modifiers,
        physical_key: None,
        pressed: true,
        repeat: false,
    }
}
pub(super) fn frame(e: &mut Editor, ctx: &Context, events: Vec<Event>) {
    let _ = ctx.run(
        RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 600.))),
            ..Default::default()
        },
        |ctx| e.draw(ctx),
    );
}
pub(super) fn normal(text: &str, at: usize) -> (Editor, Context) {
    let mut e = Editor::default();
    let ctx = Context::default();
    e.tabs[0].doc.text = text.into();
    e.tabs[0].mode = Mode::Normal;
    frame(&mut e, &ctx, vec![]);
    e.tabs[0].select(&ctx, at..at);
    (e, ctx)
}
pub(super) fn text(e: &mut Editor, ctx: &Context, s: &str) {
    frame(e, ctx, vec![Event::Text(s.into())]);
}
pub(super) fn escape(e: &mut Editor, ctx: &Context) {
    frame(e, ctx, vec![key(Key::Escape, Modifiers::NONE)]);
}
pub(super) fn register_text(e: &Editor) -> Option<&str> {
    e.ex_register
        .as_ref()
        .map(|register| register.text.as_str())
}
pub(super) const SOURCE: &str = "foo foo\nbar foo\nfoo foo";

mod marks_yank;
mod normal_put;
mod operators;
mod search_ex;
