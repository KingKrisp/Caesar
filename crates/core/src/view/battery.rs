use super::{Bus, Event, Hub, Id, RenderData, RenderQueue, View, ViewId, ID_FEEDER};
use crate::color::{BLACK, GRAY04, WHITE};
use crate::context::Context;
use crate::device::CURRENT_DEVICE;
use crate::font::{font_from_style, Fonts, MD_KIND};
use crate::framebuffer::{Framebuffer, UpdateMode};
use crate::geom::{BorderSpec, CornerSpec, Rectangle};
use crate::gesture::GestureEvent;
use crate::unit::scale_by_dpi;

pub struct Battery {
    id: Id,
    rect: Rectangle,
    children: Vec<Box<dyn View>>,
    capacity: f32,
}

impl Battery {
    pub fn new(rect: Rectangle, capacity: f32) -> Battery {
        Battery {
            id: ID_FEEDER.next(),
            rect,
            children: Vec::new(),
            capacity,
        }
    }

    pub fn update(&mut self, rq: &mut RenderQueue, context: &mut Context) {
        if let Ok(levels) = context.battery.capacity() {
            if self.capacity.round() != levels[0].round() {
                self.capacity = levels[0];
                rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
            }
        }
    }
}

impl View for Battery {
    fn handle_event(
        &mut self,
        evt: &Event,
        _hub: &Hub,
        bus: &mut Bus,
        rq: &mut RenderQueue,
        context: &mut Context,
    ) -> bool {
        match *evt {
            Event::BatteryTick => {
                self.update(rq, context);
                true
            }
            Event::Gesture(GestureEvent::Tap(center)) if self.rect.includes(center) => {
                bus.push_back(Event::ToggleNear(ViewId::BatteryMenu, self.rect));
                true
            }
            _ => false,
        }
    }

    fn render(&self, fb: &mut dyn Framebuffer, _rect: Rectangle, fonts: &mut Fonts) {
        let dpi = CURRENT_DEVICE.dpi;

        let center = self.rect.center();
        let u = |v| scale_by_dpi(v, dpi) as i32;
        let h = u(38.).min(self.rect.height() as i32 / 2);
        let w = h * 2;
        let stroke = u(3.).max(1);
        let gap = u(12.);
        let cap = u(5.);
        let pct = self.capacity.clamp(0., 100.).round() as i32;
        let mut style = MD_KIND;
        style.size = 455;
        let font = font_from_style(fonts, &style, dpi);
        let room = self.rect.width() as i32 - w - gap - cap - stroke;
        let label = format!("{pct}%");
        let plan = font.plan(&label, None, None);
        let show = room >= plan.width;
        let total = w + cap + stroke + if show { gap + plan.width } else { 0 };
        let x = center.x + total / 2 - cap - stroke - w;
        let y = center.y - h / 2;
        fb.draw_rectangle(&self.rect, WHITE);
        if show {
            font.render(
                fb,
                BLACK,
                &plan,
                pt!(x - gap - plan.width, center.y + font.x_heights.1 as i32 / 2),
            );
        }
        let body = rect![x, y, x + w, y + h];
        fb.draw_rounded_rectangle_with_border(
            &body,
            &CornerSpec::Uniform(h / 3),
            &BorderSpec {
                thickness: stroke as u16,
                color: GRAY04,
            },
            &WHITE,
        );
        let tip = rect![
            x + w + stroke,
            center.y - h / 6,
            x + w + stroke + cap,
            center.y + h / 6
        ];
        fb.draw_rounded_rectangle(&tip, &CornerSpec::East(cap / 2), GRAY04);
        let pad = 2 * stroke;
        let fill = ((w - 2 * pad) * pct + 50) / 100;
        if fill > 0 {
            let level = rect![x + pad, y + pad, x + pad + fill, y + h - pad];
            fb.draw_rounded_rectangle(
                &level,
                &CornerSpec::Uniform((h / 3 - pad).max(0).min(fill / 2)),
                BLACK,
            );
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
