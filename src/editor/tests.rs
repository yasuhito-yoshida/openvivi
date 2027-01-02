use super::*;
use eframe::egui::*;
use std::fs;

pub(super) fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}
pub(super) fn frame(e: &mut Editor, ctx: &Context, events: Vec<Event>) {
    let input = RawInput {
        events,
        screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1050., 600.))),
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| e.draw(ctx));
}

mod agent_ime;
mod dialogs;
mod file_tabs;
mod markdown;
mod ui_commands;
