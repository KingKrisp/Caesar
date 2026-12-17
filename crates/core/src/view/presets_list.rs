use super::icon::Icon;
use super::preset::Preset;
use super::{Bus, Event, Hub, Id, RenderData, RenderQueue, View, ID_FEEDER};
use crate::color::WHITE;
use crate::context::Context;
use crate::font::Fonts;
use crate::framebuffer::{Framebuffer, UpdateMode};
use crate::geom::{CycleDir, Dir, Rectangle};
use crate::gesture::GestureEvent;
use crate::settings::LightPreset;

pub struct PresetsList {
    id: Id,
    rect: Rectangle,
    pages: Vec<Vec<Box<dyn View>>>,
    current_page: usize,
}

impl PresetsList {
    pub fn new(rect: Rectangle) -> PresetsList {
        PresetsList {
            id: ID_FEEDER.next(),
            rect,
            pages: Vec::new(),
            current_page: 0,
        }
    }

    pub fn page(&self) -> usize {
        self.current_page
    }

    pub fn update(&mut self, presets: &[LightPreset], page: usize) {
        let width = self.rect.width() as i32;
        let arrow = (self.rect.height() as i32 * 2 / 3).min(width / 4);
        let slot = self.rect.height() as i32 * 3 / 2;
        let paged = presets.len() as i32 * slot > width;
        let margin = if paged { arrow } else { 0 };
        let available = width - 2 * margin;
        let count = (available / slot.max(1)).max(1) as usize;
        self.pages.clear();
        for (n, group) in presets.chunks(count).enumerate() {
            let mut children: Vec<Box<dyn View>> = Vec::new();
            let bounds = |x, w| rect![x, self.rect.min.y, x + w, self.rect.max.y];
            let left = self.rect.min.x;
            if n > 0 {
                children.push(Box::new(
                    Icon::navigation(bounds(left, arrow), CycleDir::Previous, Event::Page).without_page_hold(),
                ));
            }
            let item = available / group.len() as i32;
            for (i, preset) in group.iter().enumerate() {
                let x = left + margin + i as i32 * item;
                children.push(Box::new(Preset::new(bounds(x, item), preset.name(), n * count + i)));
            }
            if (n + 1) * count < presets.len() {
                children.push(Box::new(
                    Icon::navigation(bounds(self.rect.max.x - arrow, arrow), CycleDir::Next, Event::Page)
                        .without_page_hold(),
                ));
            }
            self.pages.push(children);
        }
        if self.pages.is_empty() {
            self.pages.push(Vec::new());
        }
        self.current_page = page.min(self.pages.len() - 1);
    }

    pub fn set_current_page(&mut self, dir: CycleDir) {
        match dir {
            CycleDir::Next if self.current_page < self.pages.len() - 1 => {
                self.current_page += 1;
            }
            CycleDir::Previous if self.current_page > 0 => {
                self.current_page -= 1;
            }
            _ => (),
        }
    }
}

impl View for PresetsList {
    fn handle_event(
        &mut self,
        evt: &Event,
        _hub: &Hub,
        _bus: &mut Bus,
        rq: &mut RenderQueue,
        _context: &mut Context,
    ) -> bool {
        match *evt {
            Event::Gesture(GestureEvent::Swipe { dir, start, .. }) if self.rect.includes(start) => match dir {
                Dir::West => {
                    self.set_current_page(CycleDir::Next);
                    rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
                    true
                }
                Dir::East => {
                    self.set_current_page(CycleDir::Previous);
                    rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
                    true
                }
                _ => false,
            },
            Event::Page(dir) => {
                self.set_current_page(dir);
                rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
                true
            }
            _ => false,
        }
    }

    fn render(&self, fb: &mut dyn Framebuffer, _rect: Rectangle, _fonts: &mut Fonts) {
        fb.draw_rectangle(&self.rect, WHITE);
    }

    fn is_background(&self) -> bool {
        true
    }

    fn rect(&self) -> &Rectangle {
        &self.rect
    }

    fn rect_mut(&mut self) -> &mut Rectangle {
        &mut self.rect
    }

    fn children(&self) -> &Vec<Box<dyn View>> {
        &self.pages[self.current_page]
    }

    fn children_mut(&mut self) -> &mut Vec<Box<dyn View>> {
        &mut self.pages[self.current_page]
    }

    fn id(&self) -> Id {
        self.id
    }
}
