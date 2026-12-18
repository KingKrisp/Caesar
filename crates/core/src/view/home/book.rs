use std::path::PathBuf;
use std::cell::OnceCell;
use crate::framebuffer::Pixmap;
use crate::device::CURRENT_DEVICE;
use crate::framebuffer::{Framebuffer, UpdateMode};
use crate::view::{View, Event, Hub, Bus, Id, ID_FEEDER, RenderQueue, RenderData};
use crate::font::{MD_TITLE, MD_AUTHOR, MD_YEAR, MD_KIND, MD_SIZE};
use crate::color::GRAY11;
use crate::color::{TEXT_NORMAL, TEXT_INVERTED_HARD};
use crate::gesture::GestureEvent;
use crate::metadata::{Info, Status};
use crate::settings::{FirstColumn, SecondColumn};
use crate::unit::scale_by_dpi;
use crate::document::{HumanSize, Location, Document};
use crate::document::pdf::PdfOpener;
use crate::font::{Fonts, font_from_style};
use crate::geom::{Rectangle, halves};
use crate::context::Context;

// Reserve 100% for books explicitly marked finished.
fn percent(progress: f32) -> u8 {
    (progress * 100.0).round().clamp(0.0, 99.0) as u8
}

pub struct Book {
    id: Id,
    rect: Rectangle,
    children: Vec<Box<dyn View>>,
    info: Info,
    index: usize,
    first_column: FirstColumn,
    second_column: SecondColumn,
    preview_path: Option<PathBuf>,
    preview: OnceCell<Pixmap>,
    active: bool,
}

impl Book {
    pub fn new(rect: Rectangle, info: Info, index: usize,
               first_column: FirstColumn, second_column: SecondColumn, preview_path: Option<PathBuf>) -> Book {
        Book {
            id: ID_FEEDER.next(),
            rect,
            children: Vec::new(),
            info,
            index,
            first_column,
            second_column,
            preview_path,
            preview: OnceCell::new(),
            active: false,
        }
    }
}

impl View for Book {
    fn handle_event(&mut self, evt: &Event, hub: &Hub, bus: &mut Bus, rq: &mut RenderQueue, _context: &mut Context) -> bool {
        match *evt {
            Event::Gesture(GestureEvent::Tap(center)) if self.rect.includes(center) => {
                self.active = true;
                rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
                hub.send(Event::Open(Box::new(self.info.clone()))).ok();
                true
            },
            Event::Gesture(GestureEvent::HoldFingerShort(center, ..)) if self.rect.includes(center) => {
                let pt = pt!(center.x, self.rect.center().y);
                bus.push_back(Event::ToggleBookMenu(Rectangle::from_point(pt), self.index));
                true
            },
            Event::RefreshBookPreview(ref path, ref preview_path) => {
                if self.info.file.path == *path {
                    self.preview.take();
                    self.preview_path = preview_path.clone();
                    rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
                    true
                } else {
                    false
                }
            },
            Event::Invalid(ref path) => {
                if self.info.file.path == *path {
                    self.active = false;
                    rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
                    true
                } else {
                    false
                }
            },
            _ => false,
        }
    }

    fn render(&self, fb: &mut dyn Framebuffer, _rect: Rectangle, fonts: &mut Fonts) {
        let dpi = CURRENT_DEVICE.dpi;

        let scheme = if self.active {
            TEXT_INVERTED_HARD
        } else {
            TEXT_NORMAL
        };

        fb.draw_rectangle(&self.rect, crate::color::WHITE);
        let inset = scale_by_dpi(12., dpi) as i32;
        let r = self.rect;
        let card = rect![r.min.x+inset,r.min.y+inset/2,r.max.x-inset,r.max.y-inset/2];
        fb.draw_rounded_rectangle(&card, &crate::geom::CornerSpec::Uniform(2*inset),
            if self.active { scheme[0] } else { crate::color::GRAY14 });

        let (title, author) = if self.first_column == FirstColumn::TitleAndAuthor {
            (self.info.shelf_title(), self.info.author.as_str())
        } else {
            let filename = self.info.file.path.file_stem()
                               .map(|v| v.to_string_lossy().into_owned())
                               .unwrap_or_default();
            (filename, "")
        };

        let year = &self.info.year;
        let file_info = &self.info.file;

        let (x_height, padding, baseline) = {
            let font = font_from_style(fonts, &MD_TITLE, dpi);
            let x_height = font.x_heights.0 as i32;
            (x_height, font.em() as i32, (self.rect.height() as i32 - 2 * x_height) / 3)
        };

        let (small_half_padding, big_half_padding) = halves(padding);
        let third_width = 6 * x_height;
        let second_width = 8 * x_height;
        let first_width = self.rect.width() as i32 - second_width - third_width;
        let mut width = first_width - padding - small_half_padding;
        let mut start_x = self.rect.min.x + padding;

        // Preview
        if let Some(preview_path) = self.preview_path.as_ref() {
            let th = self.rect.height() as i32 - x_height;
            let tw = 3 * th / 4;

            if self.preview.get().is_none() && preview_path.exists() {
                if let Some((pixmap, _)) = PdfOpener::new().and_then(|opener| {
                    opener.open(preview_path)
                }).and_then(|mut doc| {
                    doc.dims(0).and_then(|dims| {
                        let scale = (tw as f32 / dims.0).min(th as f32 / dims.1);
                        doc.pixmap(Location::Exact(0), scale, CURRENT_DEVICE.color_samples())
                    })
                }) {
                    self.preview.set(pixmap).ok();
                }
            }
            if let Some(pixmap) = self.preview.get() {
                let dx = (tw - pixmap.width as i32) / 2;
                let dy = (th - pixmap.height as i32) / 2;
                let pt = pt!(self.rect.min.x + padding + dx,
                             self.rect.min.y + x_height / 2 + dy);
                fb.draw_pixmap(pixmap, pt);
                if fb.inverted() {
                    let rect = pixmap.rect() + pt;
                    fb.invert_region(&rect);
                }
            }

            width -= tw + padding;
            start_x += tw + padding;
        }

        // Author
        let author_width = {
            let font = font_from_style(fonts, &MD_AUTHOR, dpi);
            let y = self.rect.max.y - baseline;
            let color = if self.active { scheme[1] } else { crate::color::GRAY04 };
            let mut x = start_x;
            let series = self.info.series.trim();
            if self.first_column == FirstColumn::TitleAndAuthor && !series.is_empty() {
                // Reserve the book number before shortening either name.
                let number = self.info.number.trim();
                let suffix = if number.is_empty() {
                    String::new()
                } else {
                    format!(", Book {}", number.strip_suffix(".0").unwrap_or(number))
                };
                let end = font.plan(suffix, Some(width / 3), None);
                let separator = if author.is_empty() { "" } else { "  ·  " };
                let dot = font.plan(separator, None, None);
                let available = (width - end.width - dot.width).max(0);
                let mut name = font.plan(series, Some(available), None);
                let limit = (available - name.width).max(available / 2);
                let byline = font.plan(author, Some(limit), None);
                if name.width > available - byline.width {
                    font.crop_right(&mut name, available - byline.width);
                }
                for part in [&byline, &dot, &name, &end] {
                    font.render(fb, color, part, pt!(x, y));
                    x += part.width;
                }
            } else {
                let plan = font.plan(author, Some(width), None);
                font.render(fb, color, &plan, pt!(x, y));
                x += plan.width;
            }
            x - start_x
        };

        // Title
        {
            let font = font_from_style(fonts, &MD_TITLE, dpi);
            let plan = font.plan(&title, Some(width), None);
            let dy = if author_width == 0 {
                (self.rect.height() as i32 - x_height) / 2 + x_height
            } else {
                baseline + x_height
            };

            let pt = pt!(start_x, self.rect.min.y + dy);
            font.render(fb, scheme[1], &plan, pt);
        }

        // Year or Progress
        match self.second_column {
            SecondColumn::Year => {
                let font = font_from_style(fonts, &MD_YEAR, dpi);
                let plan = font.plan(year, None, None);
                let dx = (second_width - padding - plan.width) / 2;
                let dy = (self.rect.height() as i32 - font.x_heights.1 as i32) / 2;
                let pt = pt!(self.rect.min.x + first_width + big_half_padding + dx,
                             self.rect.max.y - dy);
                font.render(fb, scheme[1], &plan, pt);
            },
            SecondColumn::Progress => {
                let center = pt!(self.rect.min.x + first_width + second_width / 2, self.rect.center().y);
                let radius = scale_by_dpi(45.0, dpi) as i32;
                let stroke = scale_by_dpi(5.0, dpi) as i32;
                match self.info.status() {
                    Status::New => {
                        // Keep untouched rows quiet.
                        let dot = radius / 4;
                        fb.draw_disk(center, dot, scheme[2]);
                        fb.draw_disk(center, dot - (stroke / 2).max(1), scheme[0]);
                    },
                    Status::Finished => {
                        fb.draw_disk(center, radius / 4, scheme[1]);
                    },
                    Status::Reading(progress) => {
                        let value = percent(progress);
                        let angle = std::f32::consts::TAU * value as f32 / 100.0;
                        let (sin, cos) = angle.sin_cos();
                        let ring = rect![center - radius, center + radius];
                        // Clockwise from twelve. A cross product avoids per-pixel trig.
                        fb.draw_rounded_rectangle_with_border(&ring, &crate::geom::CornerSpec::Uniform(radius),
                            &crate::geom::BorderSpec { thickness: 0, color: scheme[0] },
                            &|x, y| {
                                let dx = x - center.x;
                                let dy = y - center.y;
                                let before = dx as f32 * cos + dy as f32 * sin <= 0.0;
                                let filled = if value <= 50 { dx >= 0 && before && value > 0 }
                                             else { dx >= 0 || before };
                                if filled { scheme[1] } else { GRAY11 }
                            });
                        fb.draw_disk(center, radius - stroke, scheme[0]);
                        let font = font_from_style(fonts, &MD_SIZE, dpi);
                        let plan = font.plan(&format!("{}%", value), Some(2 * (radius - stroke)), None);
                        let baseline = center.y + font.x_heights.1 as i32 / 2;
                        font.render(fb, scheme[1], &plan, pt!(center.x - plan.width / 2, baseline));
                    }
                }
            },
        }

        // File kind
        {
            let kind = file_info.kind.to_uppercase();
            let font = font_from_style(fonts, &MD_KIND, dpi);
            let mut plan = font.plan(&kind, None, None);
            let letter_spacing = scale_by_dpi(3.0, dpi) as i32;
            plan.space_out(letter_spacing);
            let pt = pt!(self.rect.max.x - padding - plan.width,
                         self.rect.min.y + baseline + x_height);
            font.render(fb, scheme[1], &plan, pt);
        }

        // File size
        {
            let size = file_info.size.human_size();
            let font = font_from_style(fonts, &MD_SIZE, dpi);
            let plan = font.plan(&size, None, None);
            let pt = pt!(self.rect.max.x - padding - plan.width,
                         self.rect.max.y - baseline);
            font.render(fb, scheme[1], &plan, pt);
        }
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
