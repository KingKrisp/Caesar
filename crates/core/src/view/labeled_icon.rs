use crate::context::Context;
use crate::font::Fonts;
use crate::framebuffer::{Framebuffer, UpdateMode};
use crate::geom::Rectangle;
use crate::gesture::GestureEvent;
use crate::input::{DeviceEvent, FingerStatus};
use crate::view::{Bus, Event, Hub, Id, RenderData, RenderQueue, View, ID_FEEDER};

#[derive(Debug)]
pub struct LabeledIcon {
    id: Id,
    rect: Rectangle,
    children: Vec<Box<dyn View>>,
    event: Event,
    caption: &'static str,
    text: String,
    active: bool,
}

impl LabeledIcon {
    pub fn new(name: &str, rect: Rectangle, event: Event, text: String) -> Self {
        let caption = match name {
            "font_family" => "Typeface",
            "line_height" => "Spacing",
            "margin" => "Margins",
            _ => "Size",
        };
        Self {
            id: ID_FEEDER.next(),
            rect,
            children: Vec::new(),
            event,
            caption,
            text,
            active: false,
        }
    }

    pub fn update(&mut self, text: &str, rq: &mut RenderQueue) {
        if self.text != text {
            self.text = text.into();
            rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
        }
    }
}

impl View for LabeledIcon {
    fn handle_event(
        &mut self,
        evt: &Event,
        _hub: &Hub,
        bus: &mut Bus,
        rq: &mut RenderQueue,
        _context: &mut Context,
    ) -> bool {
        match *evt {
            Event::Device(DeviceEvent::Finger {
                status: FingerStatus::Down,
                position,
                ..
            }) if self.rect.includes(position) => {
                self.active = true;
                rq.add(RenderData::new(self.id, self.rect, UpdateMode::Fast));
                true
            }
            Event::Device(DeviceEvent::Finger {
                status: FingerStatus::Up,
                ..
            }) if self.active => {
                self.active = false;
                rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
                true
            }
            Event::Gesture(GestureEvent::Tap(p)) if self.rect.includes(p) => {
                if let Event::Show(view_id) = self.event {
                    bus.push_back(Event::ToggleNear(view_id, self.rect));
                } else {
                    bus.push_back(self.event.clone());
                }
                true
            }
            _ => false,
        }
    }

    fn render(&self, fb: &mut dyn Framebuffer, _rect: Rectangle, fonts: &mut Fonts) {
        super::surface::tile(fb, fonts, self.rect, self.caption, &self.text, self.active);
    }

    fn resize(
        &mut self,
        rect: Rectangle,
        _hub: &Hub,
        _rq: &mut RenderQueue,
        _context: &mut Context,
    ) {
        if let Event::ToggleNear(_, ref mut event_rect) = self.event {
            *event_rect = rect;
        }
        self.rect = rect;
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
