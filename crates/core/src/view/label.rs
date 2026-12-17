use crate::device::CURRENT_DEVICE;
use crate::font::{Fonts, font_from_style, NORMAL_STYLE};
use super::{View, Event, Hub, Bus, Id, ID_FEEDER, RenderQueue, RenderData, Align};
use crate::gesture::GestureEvent;
use crate::framebuffer::{Framebuffer, UpdateMode};
use crate::geom::{Point, Rectangle};
use crate::color::TEXT_NORMAL;
use crate::context::Context;

enum Typography { Normal, Heading, Caption, PanelTitle }

pub struct Label {
    typography: Typography,
    id: Id,
    rect: Rectangle,
    children: Vec<Box<dyn View>>,
    text: String,
    align: Align,
    event: Option<Event>,
    hold_event: Option<Box<dyn Fn(Point) -> Event>>,
}

impl Label {
    pub fn new(rect: Rectangle, text: String, align: Align) -> Label {
        Label {
            typography: Typography::Normal,
            id: ID_FEEDER.next(),
            rect,
            children: Vec::new(),
            text,
            align,
            event: None,
            hold_event: None,
        }
    }

    pub fn panel_title(mut self) -> Self {
        self.typography = Typography::PanelTitle;
        self
    }

    pub fn heading(mut self) -> Self {
        self.typography = Typography::Heading;
        self
    }

    pub fn caption(mut self) -> Self {
        self.typography = Typography::Caption;
        self
    }

    pub fn event(mut self, event: Option<Event>) -> Label {
        self.event = event;
        self
    }

    pub fn hold_event(mut self, event: impl Fn(Point) -> Event + 'static) -> Label {
        self.set_hold_event(event);
        self
    }

    pub(super) fn set_hold_event(&mut self, event: impl Fn(Point) -> Event + 'static) {
        self.hold_event = Some(Box::new(event));
    }

    pub fn update(&mut self, text: &str, rq: &mut RenderQueue) {
        if self.text != text {
            self.text = text.to_string();
            rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
        }
    }
}

impl View for Label {
    fn handle_event(&mut self, evt: &Event, _hub: &Hub, bus: &mut Bus, _rq: &mut RenderQueue, _context: &mut Context) -> bool {
        match *evt {
            Event::Gesture(GestureEvent::Tap(center)) if self.rect.includes(center) => {
                if let Some(event) = self.event.clone() {
                    bus.push_back(event);
                }
                true
            },
            Event::Gesture(GestureEvent::HoldFingerShort(center, _)) if self.rect.includes(center) => {
                if let Some(event) = &self.hold_event {
                    bus.push_back(event(center));
                }
                true
            },
            _ => false,
        }
    }

    fn render(&self, fb: &mut dyn Framebuffer, _rect: Rectangle, fonts: &mut Fonts) {
        let dpi = CURRENT_DEVICE.dpi;

        fb.draw_rectangle(&self.rect, TEXT_NORMAL[0]);

        let inset = crate::unit::scale_by_dpi(44.0, dpi) as i32;
        let mut style = NORMAL_STYLE;
        let (align, color) = match self.typography {
            Typography::PanelTitle => {
                style = crate::font::MD_KIND;
                style.size = 630;
                (Align::Left(0), crate::color::BLACK)
            },
            Typography::Heading => {
                let rule = rect![self.rect.min.x, self.rect.min.y, self.rect.max.x, self.rect.min.y+2];
                fb.draw_rectangle(&rule, crate::color::BLACK);
                style = crate::font::MD_KIND;
                style.size = 710;
                (Align::Left(inset), crate::color::BLACK)
            },
            Typography::Caption => {
                style.size = 443;
                (Align::Left(inset), crate::color::GRAY04)
            },
            Typography::Normal => (self.align.clone(), TEXT_NORMAL[1]),
        };
        let font = font_from_style(fonts, &style, dpi);
        let x_height = font.x_heights.0 as i32;
        let padding = if matches!(self.typography, Typography::Normal) { font.em() as i32 } else { 2 * inset };
        let max_width = self.rect.width() as i32 - padding;

        let plan = font.plan(&self.text, Some(max_width), None);

        let dx = align.offset(plan.width, self.rect.width() as i32);
        let dy = (self.rect.height() as i32 - x_height) / 2;
        let pt = pt!(self.rect.min.x + dx, self.rect.max.y - dy);

        font.render(fb, color, &plan, pt);
    }

    fn resize(&mut self, rect: Rectangle, _hub: &Hub, _rq: &mut RenderQueue, _context: &mut Context) {
        if let Some(Event::ToggleNear(_, ref mut event_rect)) = self.event.as_mut() {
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
