use std::thread;
use std::sync::{Arc, Mutex};
use std::path::PathBuf;
use lazy_static::lazy_static;
use super::book::Book;
use crate::device::CURRENT_DEVICE;
use crate::view::{View, Event, Hub, Bus, Id, ID_FEEDER, RenderQueue, RenderData};
use crate::view::{BIG_BAR_HEIGHT, THICKNESS_MEDIUM};
use crate::view::filler::Filler;
use crate::document::open;
use crate::framebuffer::{Framebuffer, UpdateMode};
use crate::settings::{FirstColumn, SecondColumn};
use crate::geom::{Rectangle, Dir, CycleDir, halves};
use crate::color::WHITE;
use crate::gesture::GestureEvent;
use crate::unit::scale_by_dpi;
use crate::metadata::Info;
use crate::geom::divide;
use crate::font::Fonts;
use crate::context::Context;

lazy_static! {
    static ref EXCLUSIVE_ACCESS: Mutex<u8> = Mutex::new(0);
}

pub struct Shelf {
    id: Id,
    pub rect: Rectangle,
    children: Vec<Box<dyn View>>,
    pub max_lines: usize,
    first_column: FirstColumn,
    second_column: SecondColumn,
    thumbnail_previews: bool,
    preview_batch: Arc<()>,
}

impl Shelf {
    pub fn new(rect: Rectangle, first_column: FirstColumn, second_column: SecondColumn, thumbnail_previews: bool) -> Shelf {
        let dpi = CURRENT_DEVICE.dpi;
        let big_height = scale_by_dpi(BIG_BAR_HEIGHT, dpi) as i32;
        let thickness = scale_by_dpi(THICKNESS_MEDIUM, dpi) as i32;
        let max_lines = ((rect.height() as i32 + thickness) / big_height) as usize;
        Shelf {
            id: ID_FEEDER.next(),
            rect,
            children: Vec::new(),
            max_lines,
            first_column,
            second_column,
            thumbnail_previews,
            preview_batch: Arc::new(()),
        }
    }

    pub fn set_first_column(&mut self, first_column: FirstColumn) {
        self.first_column = first_column;
    }

    pub fn set_second_column(&mut self, second_column: SecondColumn) {
        self.second_column = second_column;
    }

    pub fn set_thumbnail_previews(&mut self, thumbnail_previews: bool) {
        self.thumbnail_previews = thumbnail_previews;
    }

    pub fn update(&mut self, metadata: &[Info], recent: Option<&[Info]>, hub: &Hub, rq: &mut RenderQueue, context: &Context) {
        self.children.clear();
        let dpi = CURRENT_DEVICE.dpi;
        let big_height = scale_by_dpi(BIG_BAR_HEIGHT, dpi) as i32;
        let thickness = scale_by_dpi(THICKNESS_MEDIUM, dpi) as i32;
        let (small_thickness, big_thickness) = halves(thickness);
        let max_lines = ((self.rect.height() as i32 + thickness) / big_height) as usize;
        let mut y_pos = self.rect.min.y;
        // Keep the sort order and page indices intact. Compact shelves need
        // all their height for books, so omit the shortcut there.
        if max_lines >= 4 {
            if let Some(book) = recent.unwrap_or_default().iter()
                .filter(|info| matches!(info.status(), crate::metadata::Status::Reading(_)))
                .max_by_key(|info| info.reader.as_ref().map(|r| r.opened)) {
                let bottom = y_pos + big_height * 3 / 5;
                let bounds = rect![self.rect.min.x, y_pos, self.rect.max.x, bottom];
                let button = crate::view::button::Button::new(bounds, Event::Open(Box::new(book.clone())),
                    "Continue reading".into()).list_row(Some("angle-right-small")).with_value(book.title());
                self.children.push(Box::new(button));
                y_pos = bottom;
            }
        }
        let book_heights = divide(self.rect.max.y - y_pos, max_lines as i32);
        let th = big_height;
        let tw = 3 * th / 4;
        self.preview_batch = Arc::new(());
        let mut missing = Vec::new();

        for (index, info) in metadata.iter().enumerate() {
            let y_min = y_pos + if index > 0 { big_thickness } else { 0 };
            let y_max = y_pos + book_heights[index] - if index < max_lines - 1 { small_thickness } else { 0 };

            let preview_path: Option<PathBuf> = if self.thumbnail_previews {
                let thumb_path = context.library.thumbnail_preview(&info.file.path);
                if !thumb_path.exists() {
                    missing.push((info.file.path.clone(), thumb_path));
                    Some(PathBuf::default())
                } else {
                    Some(thumb_path)
                }
            } else {
                None
            };

            let book = Book::new(rect![self.rect.min.x, y_min,
                                       self.rect.max.x, y_max],
                                 info.clone(),
                                 index,
                                 self.first_column,
                                 self.second_column,
                                 preview_path);
            self.children.push(Box::new(book) as Box<dyn View>);

            if index < max_lines - 1 {
                let separator = Filler::new(rect![self.rect.min.x, y_max,
                                                  self.rect.max.x, y_max + thickness],
                                            WHITE);
                self.children.push(Box::new(separator) as Box<dyn View>);
            }

            y_pos += book_heights[index];
        }

        if !missing.is_empty() {
            // JP2 decoding must remain serialized. Drop queued work as soon
            // as the user moves to a different shelf page.
            let batch = Arc::downgrade(&self.preview_batch);
            let home = context.library.home.clone();
            let hub = hub.clone();
            thread::spawn(move || {
                for (path, thumb) in missing {
                    let _guard = EXCLUSIVE_ACCESS.lock().unwrap();
                    if batch.upgrade().is_none() { break; }
                    if !thumb.exists() {
                        let Some(image) = open(home.join(&path)).and_then(|mut doc|
                            doc.preview_pixmap(tw as f32, th as f32, CURRENT_DEVICE.color_samples()))
                            else { continue };
                        if image.save(&thumb.to_string_lossy()).is_err() { continue; }
                    }
                    if batch.upgrade().is_some() {
                        hub.send(Event::RefreshBookPreview(path, Some(thumb))).ok();
                    }
                }
            });
        }

        if metadata.len() < max_lines {
            let y_start = y_pos + if metadata.is_empty() { 0 } else { thickness };
            let filler = Filler::new(rect![self.rect.min.x, y_start,
                                           self.rect.max.x, self.rect.max.y],
                                     WHITE);
            self.children.push(Box::new(filler) as Box<dyn View>);
        }

        self.max_lines = max_lines;
        rq.add(RenderData::new(self.id, self.rect, UpdateMode::Partial));
    }
}

impl View for Shelf {
    fn handle_event(&mut self, evt: &Event, _hub: &Hub, bus: &mut Bus, _rq: &mut RenderQueue, _context: &mut Context) -> bool {
        match *evt {
            Event::Gesture(GestureEvent::Swipe { dir, start, .. }) if self.rect.includes(start) => {
                match dir {
                    Dir::West => {
                        bus.push_back(Event::Page(CycleDir::Next));
                        true
                    },
                    Dir::East => {
                        bus.push_back(Event::Page(CycleDir::Previous));
                        true
                    },
                    _ => false,
                }
            },
            _ => false,
        }
    }

    fn render(&self, _fb: &mut dyn Framebuffer, _rect: Rectangle, _fonts: &mut Fonts) {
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
