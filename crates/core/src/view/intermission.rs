use std::path::PathBuf;
use crate::device::CURRENT_DEVICE;
use crate::document::{Location, open};
use crate::geom::Rectangle;
use crate::font::{Fonts, font_from_style, MD_KIND};
use super::{View, Event, Hub, Bus, Id, ID_FEEDER, RenderQueue};
use crate::framebuffer::Framebuffer;
use crate::settings::{IntermKind, LOGO_SPECIAL_PATH, COVER_SPECIAL_PATH};
use crate::metadata::{SortMethod, BookQuery, sort};
use crate::color::{TEXT_NORMAL, TEXT_INVERTED_HARD};
use crate::context::Context;

pub struct Intermission {
    id: Id,
    rect: Rectangle,
    children: Vec<Box<dyn View>>,
    message: Message,
    halt: bool,
    share: bool,
}

pub enum Message {
    Text(String),
    Image(PathBuf),
    Cover(PathBuf),
}

impl Intermission {
    pub fn new(rect: Rectangle, kind: IntermKind, context: &Context) -> Intermission {
        let path = &context.settings.intermissions[kind];
        let message = match path.to_str() {
            Some(LOGO_SPECIAL_PATH) => Message::Text(kind.text().to_string()),
            Some(COVER_SPECIAL_PATH) => {
                let query = BookQuery {
                    reading: Some(true),
                    .. Default::default()
                };
                let (mut files, _) = context.library.list(&context.library.home, Some(&query), false);
                sort(&mut files, SortMethod::Opened, true);
                if !files.is_empty() {
                    Message::Cover(context.library.home.join(&files[0].file.path))
                } else {
                    Message::Text(kind.text().to_string())
                }
            },
            _ => Message::Image(path.clone()),
        };
        Intermission {
            id: ID_FEEDER.next(),
            rect,
            children: Vec::new(),
            message,
            share: kind == IntermKind::Share,
            halt: kind == IntermKind::PowerOff,
        }
    }
}

impl View for Intermission {
    fn handle_event(&mut self, _evt: &Event, _hub: &Hub, _bus: &mut Bus, _rq: &mut RenderQueue, _context: &mut Context) -> bool {
        true
    }

    fn render(&self, fb: &mut dyn Framebuffer, _rect: Rectangle, fonts: &mut Fonts) {
        let scheme = if self.halt {
            TEXT_INVERTED_HARD
        } else {
            TEXT_NORMAL
        };

        fb.draw_rectangle(&self.rect, scheme[0]);

        match self.message {
            Message::Text(ref text) => {
                let dpi = CURRENT_DEVICE.dpi;

                let center = self.rect.center();
                let unit = self.rect.width().min(self.rect.height()) as i32 / 32;
                let c = pt!(center.x, center.y - 2 * unit);
                let paper = if self.halt { crate::color::GRAY02 } else { crate::color::GRAY14 };
                let ink = scheme[1];
                fb.draw_disk(c, 3 * unit, paper);
                let r = 3 * unit / 2;
                if self.share {
                    // USB trident, scaled with the sleep and power symbols.
                    let point = |x: i32, y: i32| pt!(c.x + x * unit / 10, c.y + y * unit / 10);
                    let stroke = unit as f32 / 8.;
                    for (start, end) in [
                        (point(0, 14), point(0, -11)),
                        (point(0, 8), point(-10, 1)),
                        (point(-10, 1), point(-10, -5)),
                        (point(0, 3), point(10, -4)),
                        (point(10, -4), point(10, -9)),
                    ] {
                        fb.draw_segment(start, end, stroke, stroke, ink);
                    }
                    fb.draw_triangle(&[point(0, -18), point(5, -10), point(-5, -10)], ink);
                    fb.draw_disk(point(0, 14), 4 * unit / 10, ink);
                    fb.draw_disk(point(-10, -5), unit / 3, ink);
                    fb.draw_rectangle(&rect![point(7, -12), point(13, -6)], ink);
                } else if self.halt {
                    fb.draw_disk(c, r, ink);
                    fb.draw_disk(c, r - unit / 3, paper);
                    fb.draw_rectangle(&rect![c.x-unit/2,c.y-2*unit,c.x+unit/2,c.y], paper);
                    let stroke = unit as f32 / 6.;
                    fb.draw_segment(pt!(c.x,c.y-r-unit/4), pt!(c.x,c.y-unit/6), stroke, stroke, ink);
                } else {
                    fb.draw_disk(c, r, ink);
                    fb.draw_disk(pt!(c.x+unit*2/3,c.y-unit*2/3), r-unit/6, paper);
                    fb.draw_disk(pt!(c.x+unit,c.y-unit), unit/6, ink);
                }
                let mut style = MD_KIND;
                style.size = (2 * unit * 72 * 64) as u32 / dpi as u32;
                let font = font_from_style(fonts, &style, dpi);
                let plan = font.plan(text, Some(self.rect.width() as i32 - 4 * unit), None);
                font.render(fb, ink, &plan, pt!(center.x - plan.width/2, center.y + 4*unit));
            },
            Message::Image(ref path) => {
                if let Some(mut doc) = open(path) {
                    if let Some((width, height)) = doc.dims(0) {
                        let w_ratio = self.rect.width() as f32 / width;
                        let h_ratio = self.rect.height() as f32 / height;
                        let scale = w_ratio.min(h_ratio);
                        if let Some((pixmap, _)) = doc.pixmap(Location::Exact(0),
                                                              scale,
                                                              CURRENT_DEVICE.color_samples()) {
                            let dx = (self.rect.width() as i32 - pixmap.width as i32) / 2;
                            let dy = (self.rect.height() as i32 - pixmap.height as i32) / 2;
                            let pt = self.rect.min + pt!(dx, dy);
                            fb.draw_pixmap(&pixmap, pt);
                            if fb.inverted() {
                                let rect = pixmap.rect() + pt;
                                fb.invert_region(&rect);
                            }
                        }
                    }
                }
            },
            Message::Cover(ref path) => {
                if let Some(mut doc) = open(path) {
                    if let Some(pixmap) = doc.preview_pixmap(self.rect.width() as f32,
                                                             self.rect.height() as f32,
                                                             CURRENT_DEVICE.color_samples()) {
                        let dx = (self.rect.width() as i32 - pixmap.width as i32) / 2;
                        let dy = (self.rect.height() as i32 - pixmap.height as i32) / 2;
                        let pt = self.rect.min + pt!(dx, dy);
                        fb.draw_pixmap(&pixmap, pt);
                        if fb.inverted() {
                            let rect = pixmap.rect() + pt;
                            fb.invert_region(&rect);
                        }
                    }
                }
            },
        }
    }

    fn might_rotate(&self) -> bool {
        false
    }

    fn rect(&self) -> &Rectangle {
        &self.rect
    }

    fn rect_mut(&mut self) -> &mut Rectangle {
        &mut self.rect
    }

    fn children(&self) -> &Vec<Box<dyn View>> {
        &self.children
    }

    fn children_mut(&mut self) -> &mut Vec<Box<dyn View>> {
        &mut self.children
    }

    fn id(&self) -> Id {
        self.id
    }
}
