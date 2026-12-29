use super::{Markdown, Node, plain};
use eframe::egui::*;
use pulldown_cmark::{Event as MdEvent, HeadingLevel, Tag};
use std::path::{Path, PathBuf};
#[derive(Clone)]
struct InlineStyle {
    size: f32,
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: Option<String>,
}
fn rich(text: String, s: &InlineStyle) -> RichText {
    let mut text = RichText::new(text)
        .size(s.size)
        .color(crate::appearance::TEXT_COLOR);
    if s.bold {
        text = text.strong()
    }
    if s.italic {
        text = text.italics()
    }
    if s.strike {
        text = text.strikethrough()
    }
    if s.code {
        text = text.monospace().background_color(Color32::from_gray(235))
    }
    text
}
pub(super) enum Destination {
    Anchor(String),
    Web(String),
    Local(PathBuf),
}
pub(super) fn destination(
    url: &str,
    base: Option<&Path>,
    image: bool,
) -> Result<Destination, String> {
    if url.starts_with('#') && !image {
        return Ok(Destination::Anchor(url[1..].into()));
    }
    if url.starts_with("http://") || url.starts_with("https://") {
        return if image {
            Err("外部画像は自動取得しません".into())
        } else {
            Ok(Destination::Web(url.into()))
        };
    }
    if url.contains(':') && !Path::new(url).is_absolute() {
        return Err("未対応のリンク形式です".into());
    }
    let path = Path::new(url);
    let path = if path.is_absolute() {
        path.to_owned()
    } else {
        base.ok_or("保存後に参照できます")?.join(path)
    };
    Ok(Destination::Local(path))
}
pub(super) struct Renderer<'a> {
    pub state: &'a mut Markdown,
    pub base: Option<&'a Path>,
    pub open: Option<PathBuf>,
    pub notice: Option<String>,
}
impl Renderer<'_> {
    fn link(&mut self, ui: &mut Ui, url: &str) {
        match destination(url, self.base, false) {
            Ok(Destination::Anchor(anchor)) => self.state.anchor = Some(anchor),
            Ok(Destination::Web(url)) => ui.ctx().open_url(OpenUrl::new_tab(url)),
            Ok(Destination::Local(path)) => {
                if path.extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown")
                }) {
                    self.open = Some(path)
                } else {
                    self.notice = Some("リンク先はMarkdown文書ではありません".into())
                }
            }
            Err(e) => self.notice = Some(e),
        }
    }
    fn inline(&mut self, ui: &mut Ui, nodes: &[Node], style: &InlineStyle) {
        for node in nodes {
            if let Some(tag) = &node.tag {
                let mut style = style.clone();
                match tag {
                    Tag::Strong => style.bold = true,
                    Tag::Emphasis => style.italic = true,
                    Tag::Strikethrough => style.strike = true,
                    Tag::Link { dest_url, .. } => style.link = Some(dest_url.to_string()),
                    Tag::Image { dest_url, .. } => {
                        self.image(ui, dest_url, &plain(&node.children));
                        continue;
                    }
                    _ => {}
                }
                self.inline(ui, &node.children, &style);
                continue;
            }
            match &node.event {
                Some(
                    MdEvent::Text(s) | MdEvent::Html(s) | MdEvent::InlineHtml(s) | MdEvent::Code(s),
                ) => {
                    let mut st = style.clone();
                    if matches!(&node.event, Some(MdEvent::Code(_))) {
                        st.code = true
                    }
                    let text = rich(s.to_string(), &st);
                    if let Some(url) = &style.link {
                        if ui.link(text).on_hover_text(url).clicked() {
                            self.link(ui, url)
                        }
                    } else {
                        ui.add(Label::new(text).selectable(true));
                    }
                }
                Some(MdEvent::SoftBreak) => {
                    ui.label(" ");
                }
                Some(MdEvent::HardBreak) => {
                    ui.end_row();
                }
                Some(MdEvent::TaskListMarker(checked)) => {
                    ui.label(if *checked { "☑" } else { "☐" });
                }
                Some(MdEvent::Rule) => {
                    ui.separator();
                }
                _ => {}
            }
        }
    }
    pub(super) fn image(&mut self, ui: &mut Ui, url: &str, alt: &str) {
        let path = match destination(url, self.base, true) {
            Ok(Destination::Local(p)) => p,
            Err(e) => {
                ui.label(format!("[{alt}] {e}"));
                return;
            }
            _ => return,
        };
        if !self.state.images.contains_key(&path) {
            let result = (|| {
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase();
                if !matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
                    return Err("PNG/JPEGのみ対応".into());
                }
                let reader = image::ImageReader::open(&path).map_err(|e| e.to_string())?;
                let mut reader = reader.with_guessed_format().map_err(|e| e.to_string())?;
                let mut limits = image::Limits::default();
                limits.max_image_width = Some(8192);
                limits.max_image_height = Some(8192);
                limits.max_alloc = Some(128 * 1024 * 1024);
                reader.limits(limits);
                let img = reader.decode().map_err(|e| e.to_string())?.into_rgba8();
                let color = ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    img.as_raw(),
                );
                Ok(ui
                    .ctx()
                    .load_texture(path.display().to_string(), color, TextureOptions::LINEAR))
            })();
            self.state.images.insert(path.clone(), result);
        }
        match &self.state.images[&path] {
            Ok(texture) => {
                let size = texture.size_vec2();
                let factor = (ui.available_width() / size.x).clamp(0.01, 1.);
                ui.add(Image::new((texture.id(), size * factor)))
                    .on_hover_text(alt);
            }
            Err(e) => {
                ui.label(format!("[{alt}] 読み込めません — {e}"));
            }
        }
    }
    fn item(&mut self, ui: &mut Ui, nodes: &[Node]) {
        let size = crate::appearance::markdown_size(ui.ctx());
        let style = InlineStyle {
            size,
            bold: false,
            italic: false,
            strike: false,
            code: false,
            link: None,
        };
        let mut start = 0;
        for (i, node) in nodes.iter().enumerate() {
            if matches!(
                node.tag,
                Some(Tag::List(_) | Tag::Paragraph | Tag::CodeBlock(_) | Tag::BlockQuote(_))
            ) {
                if start < i {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        self.inline(ui, &nodes[start..i], &style);
                    });
                }
                self.blocks(ui, std::slice::from_ref(node));
                start = i + 1;
            }
        }
        if start < nodes.len() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                self.inline(ui, &nodes[start..], &style);
            });
        }
    }
    pub(super) fn blocks(&mut self, ui: &mut Ui, nodes: &[Node]) {
        let size = crate::appearance::markdown_size(ui.ctx());
        let style = InlineStyle {
            size,
            bold: false,
            italic: false,
            strike: false,
            code: false,
            link: None,
        };
        for node in nodes {
            match &node.tag {
                Some(Tag::Heading { level, .. }) => {
                    let mut style = style.clone();
                    style.size = crate::appearance::heading_size(
                        ui.ctx(),
                        match level {
                            HeadingLevel::H1 => 1,
                            HeadingLevel::H2 => 2,
                            HeadingLevel::H3 => 3,
                            HeadingLevel::H4 => 4,
                            HeadingLevel::H5 => 5,
                            HeadingLevel::H6 => 6,
                        },
                    );
                    style.bold = true;
                    ui.add_space(8.);
                    let r = ui
                        .horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.;
                            self.inline(ui, &node.children, &style)
                        })
                        .response
                        .rect;
                    let title = plain(&node.children)
                        .to_lowercase()
                        .chars()
                        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
                        .collect::<String>()
                        .replace(' ', "-");
                    let count = self.state.counts.entry(title.clone()).or_default();
                    let anchor = if *count == 0 {
                        title
                    } else {
                        format!("{title}-{count}")
                    };
                    *count += 1;
                    self.state.headings.insert(anchor, r);
                    ui.add_space(4.);
                }
                Some(Tag::Paragraph) => {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        self.inline(ui, &node.children, &style);
                    });
                    ui.add_space(6.);
                }
                Some(Tag::CodeBlock(_)) => {
                    Frame::NONE
                        .fill(Color32::from_gray(241))
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ScrollArea::horizontal()
                                .id_salt(ui.next_auto_id())
                                .show(ui, |ui| {
                                    ui.add(
                                        Label::new(
                                            RichText::new(plain(&node.children))
                                                .monospace()
                                                .size(size),
                                        )
                                        .extend()
                                        .selectable(true),
                                    );
                                });
                        });
                    ui.add_space(8.);
                }
                Some(Tag::BlockQuote(_)) => {
                    ui.horizontal(|ui| {
                        let x = ui.cursor().min;
                        ui.add_space(14.);
                        let r = ui.vertical(|ui| self.blocks(ui, &node.children));
                        ui.painter().vline(
                            x.x + 5.,
                            r.response.rect.y_range(),
                            Stroke::new(3_f32, Color32::LIGHT_GRAY),
                        );
                    });
                    ui.add_space(6.);
                }
                Some(Tag::List(start)) => {
                    for (i, item) in node.children.iter().enumerate() {
                        ui.horizontal_top(|ui| {
                            ui.label(start.map_or("•".into(), |s| format!("{}.", s + i as u64)));
                            ui.vertical(|ui| self.item(ui, &item.children));
                        });
                    }
                }
                Some(Tag::Table(alignments)) => {
                    let mut widths = vec![75_f32; alignments.len()];
                    for row in &node.children {
                        for (i, cell) in row.children.iter().enumerate() {
                            if let Some(width) = widths.get_mut(i) {
                                *width = width.max(
                                    ui.fonts(|f| {
                                        f.layout_no_wrap(
                                            plain(&cell.children),
                                            FontId::proportional(size),
                                            Color32::BLACK,
                                        )
                                        .size()
                                        .x
                                    }) + 22.,
                                );
                            }
                        }
                    }

                    ScrollArea::horizontal()
                        .id_salt(ui.next_auto_id())
                        .show(ui, |ui| {
                            Grid::new(ui.next_auto_id())
                                .striped(true)
                                .spacing(vec2(18., 10.))
                                .show(ui, |ui| {
                                    for row in &node.children {
                                        for (i, cell) in row.children.iter().enumerate() {
                                            let align = match alignments.get(i) {
                                                Some(pulldown_cmark::Alignment::Right) => {
                                                    Align::RIGHT
                                                }
                                                Some(pulldown_cmark::Alignment::Center) => {
                                                    Align::Center
                                                }
                                                _ => Align::LEFT,
                                            };
                                            let mut style = style.clone();
                                            style.bold = matches!(row.tag, Some(Tag::TableHead));
                                            ui.with_layout(Layout::top_down(align), |ui| {
                                                ui.set_width(widths[i]);
                                                ui.horizontal_wrapped(|ui| {
                                                    self.inline(ui, &cell.children, &style)
                                                });
                                            });
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                    ui.add_space(8.);
                }
                Some(Tag::Item) => self.blocks(ui, &node.children),
                Some(_) => {
                    ui.horizontal_wrapped(|ui| self.inline(ui, std::slice::from_ref(node), &style));
                }
                None if matches!(node.event, Some(MdEvent::Rule)) => {
                    ui.separator();
                }
                None => {
                    ui.horizontal_wrapped(|ui| self.inline(ui, std::slice::from_ref(node), &style));
                }
            }
        }
    }
}
