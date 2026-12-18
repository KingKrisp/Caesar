use crate::framebuffer::{Framebuffer, UpdateMode};
use crate::gesture::GestureEvent;
use crate::input::DeviceEvent;
use crate::view::{View, Event, Hub, Bus, Id, ID_FEEDER, RenderQueue, RenderData, ViewId, Align};
use crate::view::icon::Icon;
use crate::view::clock::Clock;
use crate::view::battery::Battery;
use crate::view::label::Label;
use crate::geom::{Point, Rectangle};
use crate::font::Fonts;
use crate::context::Context;

#[derive(Debug)]
pub struct TopBar {
    id: Id,
    rect: Rectangle,
    children: Vec<Box<dyn View>>,
}

impl TopBar {
    pub fn new(rect: Rectangle, root_event: Event, title: String, context: &mut Context) -> Self {
        let (bar, heading) = Self::split(rect);
        let mut top = Self::controls(bar, root_event, context);
        let label = Label::new(heading, title, Align::Left(0)).heading()
            .event(Some(Event::ToggleNear(ViewId::TitleMenu, heading)));
        top.children.push(Box::new(label));
        top.rect = rect;
        top
    }

    fn split(rect: Rectangle) -> (Rectangle, Rectangle) {
        let y = rect.min.y + rect.height() as i32 / 2;
        (rect![rect.min.x, rect.min.y, rect.max.x, y], rect![rect.min.x, y, rect.max.x, rect.max.y])
    }

    // Keep the clock centered between equally sized light and battery controls.
    fn slots(rect: Rectangle) -> [Rectangle; 5] {
        let side = rect.height() as i32;
        let inner = (rect.width() as i32 - 2 * side) / 3;
        let left = rect.min.x + side;
        let right = rect.max.x - side;
        let slot = |a, b| rect![a, rect.min.y, b, rect.max.y];
        [slot(rect.min.x, left), slot(left, left + inner),
         slot(left + inner, right - inner), slot(right - inner, right), slot(right, rect.max.x)]
    }

    pub fn library(rect: Rectangle, context: &mut Context) -> Self {
        Self::controls(rect, Event::Toggle(ViewId::SearchBar), context)
    }

    pub(super) fn controls(rect: Rectangle, root_event: Event, context: &mut Context) -> Self {
        let root = if matches!(root_event, Event::Back) { "back" } else { "search" };
        let [search, light, center, battery, menu] = Self::slots(rect);
        let mut clock = Clock::new(&mut center.clone(), context);
        *clock.rect_mut() = center;
        let name = if context.settings.frontlight { "frontlight" } else { "frontlight-disabled" };
        let capacity = context.battery.capacity().map_or(0.0, |v| v[0]);
        Self {
            id: ID_FEEDER.next(), rect,
            children: vec![
                Box::new(Icon::new(root, search, root_event).capsule()),
                Box::new(Icon::new(name, light, Event::Show(ViewId::Frontlight)).capsule()),
                Box::new(clock),
                Box::new(Battery::new(battery, capacity)),
                Box::new(Icon::new("menu", menu, Event::ToggleNear(ViewId::MainMenu, menu)).capsule()),
            ],
        }
    }

    pub fn with_title_hold_event(mut self, event: impl Fn(Point) -> Event + 'static) -> Self {
        self.children[5].downcast_mut::<Label>().unwrap().set_hold_event(event);
        self
    }

    pub fn update_root_icon(&mut self, name: &str, rq: &mut RenderQueue) {
        let icon = self.child_mut(0).downcast_mut::<Icon>().unwrap();
        if icon.name != name {
            icon.name = name.to_string();
            rq.add(RenderData::new(icon.id(), *icon.rect(), UpdateMode::Gui));
        }
    }

    pub fn update_title_label(&mut self, title: &str, rq: &mut RenderQueue) {
        let title_label = self.children[5].as_mut().downcast_mut::<Label>().unwrap();
        title_label.update(title, rq);
    }

    pub fn update_frontlight_icon(&mut self, rq: &mut RenderQueue, context: &mut Context) {
        let name = if context.settings.frontlight { "frontlight" } else { "frontlight-disabled" };
        let icon = self.child_mut(1).downcast_mut::<Icon>().unwrap();
        if icon.name == name { return; }
        icon.name = name.to_string();
        rq.add(RenderData::new(icon.id(), *icon.rect(), UpdateMode::Gui));
    }

    pub fn update_clock_label(&mut self, rq: &mut RenderQueue) {
        if let Some(clock_label) = self.children[2].downcast_mut::<Clock>() {
            clock_label.update(rq);
        }
    }

    pub fn update_battery_widget(&mut self, rq: &mut RenderQueue, context: &mut Context) {
        if let Some(battery_widget) = self.children[3].downcast_mut::<Battery>() {
            battery_widget.update(rq, context);
        }
    }

    pub fn reseed(&mut self, rq: &mut RenderQueue, context: &mut Context) {
        let slot = *self.children[2].rect();
        let mut clock = Clock::new(&mut slot.clone(), context);
        *clock.rect_mut() = slot;
        self.children[2] = Box::new(clock);
        self.update_frontlight_icon(rq, context);
        self.update_clock_label(rq);
        self.update_battery_widget(rq, context);
        rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
    }
}

impl View for TopBar {
    fn handle_event(&mut self, evt: &Event, _hub: &Hub, _bus: &mut Bus, rq: &mut RenderQueue, context: &mut Context) -> bool {
        match *evt {
            Event::ToggleFrontlight => {
                self.update_frontlight_icon(rq, context);
                true
            },
            Event::Gesture(GestureEvent::Tap(center)) |
            Event::Gesture(GestureEvent::HoldFingerShort(center, ..)) if self.rect.includes(center) => true,
            Event::Gesture(GestureEvent::Swipe { start, end, .. }) if self.rect.includes(start) && self.rect.includes(end) => true,
            Event::Device(DeviceEvent::Finger { position, .. }) if self.rect.includes(position) => true,
            _ => false,
        }
    }

    fn render(&self, _fb: &mut dyn Framebuffer, _rect: Rectangle, _fonts: &mut Fonts) {
    }

    fn resize(&mut self, rect: Rectangle, hub: &Hub, rq: &mut RenderQueue, context: &mut Context) {
        let bar = if let Some(title) = self.children.get_mut(5) {
            let (bar, heading) = Self::split(rect);
            title.resize(heading, hub, rq, context);
            bar
        } else { rect };
        for (child, slot) in self.children.iter_mut().zip(Self::slots(bar)) {
            child.resize(slot, hub, rq, context);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titled_and_library_controls_share_positions_after_rotation() {
        for width in [1072, 1448] {
            let (bar, heading) = TopBar::split(rect![0, 0, width, 242]);
            assert_eq!(bar.max.y, heading.min.y);
            let slots = TopBar::slots(bar);
            assert_eq!(slots, TopBar::slots(rect![0, 0, width, 121]));
            assert_eq!(slots[2].min.x + slots[2].max.x, width);
            assert_eq!(slots[0].min.x, 0);
            assert_eq!(slots[4].max.x, width);
            for pair in slots.windows(2) {
                assert_eq!(pair[0].max.x, pair[1].min.x);
            }
        }
    }
}
