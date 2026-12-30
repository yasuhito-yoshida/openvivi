mod render;
use super::Editor;
use eframe::egui::*;
use pulldown_cmark::{Event as MdEvent, Options, Parser, Tag};
use render::Renderer;
#[cfg(test)]
use render::{Destination, destination};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Instant,
};
#[derive(Clone)]
struct Node {
    tag: Option<Tag<'static>>,
    event: Option<MdEvent<'static>>,
    children: Vec<Node>,
}
fn parse(text: &str) -> Vec<Node> {
    let mut stack = vec![Node {
        tag: None,
        event: None,
        children: vec![],
    }];
    for event in Parser::new_ext(
        text,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    ) {
        match event {
            MdEvent::Start(tag) => stack.push(Node {
                tag: Some(tag.into_static()),
                event: None,
                children: vec![],
            }),
            MdEvent::End(_) => {
                let node = stack.pop().unwrap();
                stack.last_mut().unwrap().children.push(node)
            }
            e => stack.last_mut().unwrap().children.push(Node {
                tag: None,
                event: Some(e.into_static()),
                children: vec![],
            }),
        }
    }
    stack.pop().unwrap().children
}
fn plain(nodes: &[Node]) -> String {
    nodes
        .iter()
        .map(|n| match &n.event {
            Some(MdEvent::Text(s) | MdEvent::Code(s)) => s.to_string(),
            _ => plain(&n.children),
        })
        .collect()
}

pub(super) fn render_agent_markdown(ui: &mut Ui, text: &str) {
    let nodes = parse(text);
    let mut state = Markdown::default();
    let mut renderer = Renderer {
        state: &mut state,
        base: None,
        open: None,
        notice: None,
    };
    renderer.blocks(ui, &nodes);
}

#[derive(Default)]
pub struct Markdown {
    pub open: bool,
    pub focused: bool,
    pub small_preview: bool,
    rect: Option<Rect>,
    scroll: Vec2,
    source: String,
    pending: String,
    changed: Option<Instant>,
    nodes: Vec<Node>,
    images: HashMap<PathBuf, Result<TextureHandle, String>>,
    anchor: Option<String>,
    headings: HashMap<String, Rect>,
    counts: HashMap<String, usize>,
}
impl Markdown {
    fn refresh(&mut self, text: &str, ctx: &Context) {
        if self.source == text {
            self.pending.clear();
            self.changed = None;
            return;
        }
        if self.nodes.is_empty() {
            self.nodes = parse(text);
            self.source = text.into();
            return;
        }
        if self.pending != text {
            self.pending = text.into();
            self.changed = Some(Instant::now());
        }
        if self.changed.is_some_and(|t| t.elapsed().as_millis() >= 300) {
            self.nodes = parse(text);
            self.source = text.into();
            self.pending.clear();
            self.changed = None;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
    }
}
impl Editor {
    pub(super) fn markdown_enabled(&self) -> bool {
        !self.tabs[self.active].edit.table
            && !self.tools.recording
            && self.tools.play.is_none()
            && !self.vi.active()
            && self.dialog.is_none()
            && self.tools.window.is_none()
    }
    pub(super) fn set_markdown(&mut self, open: bool) -> Result<(), String> {
        if !self.markdown_enabled() {
            return Err("現在はMarkdown表示を切り替えられません".into());
        }
        let m = &mut self.tabs[self.active].markdown;
        m.open = open;
        m.focused = false;
        m.small_preview = true;
        Ok(())
    }
    pub(super) fn markdown_keys(&mut self, ctx: &Context) {
        let tab = &mut self.tabs[self.active];
        let id = tab.id;
        let m = &mut tab.markdown;
        if !m.open || self.dialog.is_some() || self.tools.window.is_some() || self.vi.active() {
            return;
        }
        if ctx.input(|i| i.pointer.any_pressed())
            && let Some(p) = ctx.input(|i| i.pointer.interact_pos())
        {
            m.focused = m.rect.is_some_and(|r| r.contains(p));
            if m.focused {
                ctx.memory_mut(|memory| memory.surrender_focus(Id::new(("doc", id))));
            }
        }
        let narrow = ctx.screen_rect().width() < 640.;
        if narrow && m.small_preview {
            m.focused = true;
        }
        if !m.focused {
            return;
        }
        ctx.input_mut(|i| {
            let escape = i.consume_key(Modifiers::NONE, Key::Escape);
            if escape {
                m.focused = false;
                if narrow {
                    m.small_preview = false;
                }
                return;
            }
            let mut amount = 0.;
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                amount += 32.
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                amount -= 32.
            }
            if i.consume_key(Modifiers::NONE, Key::PageDown) {
                amount += 400.
            }
            if i.consume_key(Modifiers::NONE, Key::PageUp) {
                amount -= 400.
            }
            if i.consume_key(Modifiers::NONE, Key::Home) {
                m.scroll.y = 0.
            }
            if i.consume_key(Modifiers::NONE, Key::End) {
                m.scroll.y = f32::MAX;
            }
            for event in &i.events {
                if let Event::Text(s) = event {
                    if s == "j" {
                        amount += 32.
                    }
                    if s == "k" {
                        amount -= 32.
                    }
                }
            }
            m.scroll.y = (m.scroll.y + amount).max(0.);
            i.events.retain(|e| {
                !matches!(
                    e,
                    Event::Text(_)
                        | Event::Paste(_)
                        | Event::Cut
                        | Event::Ime(_)
                        | Event::Key {
                            key: Key::I
                                | Key::A
                                | Key::O
                                | Key::X
                                | Key::Delete
                                | Key::Backspace
                                | Key::Enter
                                | Key::Tab,
                            ..
                        }
                )
            });
        });
    }
    pub(super) fn markdown_panel(&mut self, ctx: &Context) -> bool {
        let blocked = self.blocked();
        let tab = &mut self.tabs[self.active];
        if !tab.markdown.open {
            return false;
        }
        let id = tab.id;
        let base = tab.doc.path().and_then(Path::parent).map(PathBuf::from);
        let narrow = ctx.available_rect().width() < 640.;
        let mut close = false;
        let mut open = None;
        let mut notice = None;
        if narrow {
            TopBottomPanel::top("markdown-switch").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(!tab.markdown.small_preview, "編集")
                        .clicked()
                    {
                        tab.markdown.small_preview = false;
                        tab.markdown.focused = false;
                    }
                    if ui
                        .selectable_label(tab.markdown.small_preview, "プレビュー")
                        .clicked()
                    {
                        tab.markdown.small_preview = true;
                        tab.markdown.focused = true;
                    }
                });
            });
            if !tab.markdown.small_preview {
                return false;
            }
        }
        tab.markdown.refresh(&tab.doc.text, ctx);
        let m = &mut tab.markdown;
        let draw = |ui: &mut Ui| {
            if blocked {
                ui.disable();
            }
            m.rect = Some(ui.max_rect());
            ui.horizontal(|ui| {
                ui.strong("Markdownプレビュー");
                if ui.button("閉じる").clicked() {
                    close = true;
                }
            });
            ui.separator();
            let nodes = m.nodes.clone();
            m.headings.clear();
            m.counts.clear();
            let scroll = ScrollArea::both()
                .id_salt(("markdown", id))
                .auto_shrink([false, false])
                .scroll_offset(m.scroll)
                .show(ui, |ui| {
                    let mut renderer = Renderer {
                        state: m,
                        base: base.as_deref(),
                        open: None,
                        notice: None,
                    };
                    renderer.blocks(ui, &nodes);
                    open = renderer.open;
                    notice = renderer.notice;
                    if let Some(anchor) = &renderer.state.anchor
                        && let Some(rect) = renderer.state.headings.get(anchor)
                    {
                        ui.scroll_to_rect(*rect, Some(Align::Min));
                        renderer.state.anchor = None;
                    }
                });
            m.scroll = scroll.state.offset;
        };
        if narrow {
            CentralPanel::default()
                .frame(Frame::NONE.fill(Color32::WHITE).inner_margin(12))
                .show(ctx, draw);
        } else {
            let default = ctx.available_rect().width() / 2.;
            SidePanel::right(Id::new(("markdown", id)))
                .resizable(true)
                .default_width(default)
                .width_range(240.0..=ctx.available_rect().width() - 240.)
                .frame(Frame::NONE.fill(Color32::WHITE).inner_margin(12))
                .show(ctx, draw);
        }
        if close {
            tab.markdown.open = false;
            tab.markdown.focused = false;
        }
        if let Some(e) = notice {
            self.error = e
        }
        if let Some(path) = open {
            self.open(path);
            if self.error.is_empty() {
                let _ = self.set_markdown(true);
            }
        }
        narrow
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_debounce_and_local_image() {
        let ctx = Context::default();
        let mut state = Markdown::default();
        state.refresh("# Old", &ctx);
        assert_eq!(state.source, "# Old");
        state.refresh("# New", &ctx);
        assert_eq!(state.source, "# Old");
        state.changed = Some(Instant::now() - std::time::Duration::from_secs(1));
        state.refresh("# New", &ctx);
        assert_eq!(state.source, "# New");
        let root = std::env::temp_dir().join(format!("openvivi-md-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("image.png");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]))
            .save(&path)
            .unwrap();
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let mut render = Renderer {
                    state: &mut state,
                    base: Some(&root),
                    open: None,
                    notice: None,
                };
                render.image(ui, "image.png", "画像");
            });
        });
        assert!(state.images[&path].is_ok());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn structure_and_link_policy() {
        let nodes = parse("# 見出し\n\n**太字**\n\n|A|B|\n|-:|:-|\n|1|2|\n\n- [x] 完了");
        assert!(
            nodes
                .iter()
                .any(|n| matches!(n.tag, Some(Tag::Heading { .. })))
        );
        assert!(nodes.iter().any(|n| matches!(n.tag, Some(Tag::Table(_)))));
        assert!(destination("https://host/image.png", None, true).is_err());
        assert!(destination("javascript:alert(1)", None, false).is_err());
        assert!(destination("img.png", None, true).is_err());
        assert!(matches!(
            destination("file.md", Some(Path::new("/tmp")), false).unwrap(),
            Destination::Local(_)
        ));
    }
}
