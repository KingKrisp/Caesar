use crate::device::CURRENT_DEVICE;
use crate::geom::{Point, Rectangle, CornerSpec, BorderSpec};
use crate::font::{Fonts, font_from_style, NORMAL_STYLE};
use super::{View, Event, Hub, Bus, Id, ID_FEEDER, RenderQueue, RenderData};
use super::{THICKNESS_MEDIUM, BORDER_RADIUS_LARGE};
use crate::framebuffer::{Framebuffer, UpdateMode};
use crate::input::{DeviceEvent, FingerStatus};
use crate::gesture::GestureEvent;
use crate::color::{TEXT_NORMAL, TEXT_INVERTED_HARD};
use crate::unit::scale_by_dpi;
use crate::context::Context;

enum Appearance {
    Button,
    Row(Option<&'static str>),
    Toolbar,
    CalculatorKey,
}

pub struct Button {
    appearance: Appearance,
    id: Id,
    rect: Rectangle,
    children: Vec<Box<dyn View>>,
    event: Event,
    hold_event: Option<Box<dyn Fn(Point) -> Event>>,
    text: String,
    value: Option<String>,
    meter: Option<f32>,
    active: bool,
    pub disabled: bool,
}

impl Button {
    pub fn new(rect: Rectangle, event: Event, text: String) -> Button {
        Button {
            appearance: Appearance::Button,
            id: ID_FEEDER.next(),
            rect,
            children: Vec::new(),
            event,
            hold_event: None,
            text,
            value: None,
            meter: None,
            active: false,
            disabled: false,
        }
    }

    pub fn set_text(&mut self, text: &str, rq: &mut RenderQueue) {
        self.text = text.into();
        rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
    }

    pub(super) fn set_value(&mut self, value: String, rq: &mut RenderQueue) {
        self.value = Some(value);
        rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
    }

    pub fn list_row(mut self, mark: Option<&'static str>) -> Self {
        self.appearance = Appearance::Row(mark);
        self
    }

    pub(super) fn calculator_key(mut self) -> Self {
        self.appearance = Appearance::CalculatorKey;
        self
    }

    pub fn toolbar(mut self) -> Self {
        self.appearance = Appearance::Toolbar;
        self
    }

    fn render_row(&self, mark: Option<&str>, fb: &mut dyn Framebuffer, fonts: &mut Fonts) {
        use crate::color::{BLACK, WHITE, GRAY04, GRAY11};
        let dpi = CURRENT_DEVICE.dpi;
        let inset = scale_by_dpi(44.0, dpi) as i32;
        let gap = inset / 2;
        let r = self.rect;
        let left = r.min.x + inset;
        let mut right = r.max.x - inset;
        let highlighted = self.active != matches!(self.event, Event::Open(_));
        let ink = if highlighted { WHITE } else { BLACK };
        fb.draw_rectangle(&r, WHITE);
        let pad = (r.height() as i32 / 17).max(2);
        let card = rect![r.min.x + gap, r.min.y + pad, r.max.x - gap, r.max.y - pad];
        let radius = (r.height() as i32 / 4).min(gap);
        fb.draw_rounded_rectangle(&card, &CornerSpec::Uniform(radius),
            if highlighted { BLACK } else { crate::color::GRAY14 });
        if let Some(name) = mark {
            let icon = &super::icon::ICONS_PIXMAPS[name];
            let p = pt!(right - icon.width as i32, r.min.y + (r.height() as i32 - icon.height as i32)/2);
            fb.draw_blended_pixmap(icon, p, ink);
            right = p.x - gap;
        }
        if let Event::Select(super::EntryId::SettingsSection(section)) = self.event {
            let (icon, detail) = match section {
                0 => ("frontlight", "System font, orientation and refresh"),
                1 => ("moon", "Sleep, cover and power off"),
                2 => ("book-open", "Book fonts, spacing and margins"),
                3 => ("books", "Covers, folders and scanning"),
                4 => ("sliders", "Shortcuts, gestures and touch zones"),
                _ => ("gear", "Date, time, keyboard and USB"),
            };
            let side = r.height() as i32 * 3 / 5;
            let y = r.center().y;
            let tile = rect![left,y-side/2,left+side,y+side/2];
            fb.draw_rounded_rectangle(&tile,&CornerSpec::Uniform(side/4),ink);
            let glyph = &super::icon::ICONS_PIXMAPS[icon];
            fb.draw_blended_pixmap(glyph,pt!(tile.center().x-glyph.width as i32/2,y-glyph.height as i32/2),
                if highlighted {BLACK} else {WHITE});
            let x = tile.max.x + gap*3/2;
            let mut title = crate::font::MD_KIND;
            title.size = 570;
            let mut caption = NORMAL_STYLE;
            caption.size = 420;
            for (style, text, cy, color) in [(title,self.text.as_str(),y-side/5,ink),
                (caption,detail,y+side/4,if highlighted {WHITE} else {GRAY04})] {
                let f = font_from_style(fonts,&style,dpi);
                let plan = f.plan(text,Some((right-x).max(1)),None);
                f.render(fb,color,&plan,pt!(x,cy+f.x_heights.1 as i32/2));
            }
            return;
        }
        let font = font_from_style(fonts, &NORMAL_STYLE, dpi);
        let y = r.max.y - (r.height() as i32 - font.x_heights.0 as i32)/2;
        if let Some(value) = &self.value {
            if mark.is_none() && !self.disabled && matches!(value.as_str(), "On" | "Off") {
                let h = r.height() as i32 / 5;
                let cy = r.center().y;
                let on = value == "On";
                let track = rect![right-4*h,cy-h,right,cy+h];
                fb.draw_rounded_rectangle(&track, &CornerSpec::Uniform(h),
                    if on { ink } else { GRAY11 });
                let x = if on { right-h } else { right-3*h };
                fb.draw_disk(pt!(x,cy), h*3/4, if on && self.active { BLACK } else { WHITE });
                let plan = font.plan(&self.text, Some(right-4*h-gap-left), None);
                font.render(fb, ink, &plan, pt!(left,y));
                return;
            }
            if mark.is_none() && !self.disabled {
                right -= super::icon::ICONS_PIXMAPS["angle-right-small"].width as i32 + gap;
            }
            let label = font.plan(&self.text, None, None);
            let room = right - left - gap;
            let limit = (room - label.width).max(room * 2 / 5);
            let plan = font.plan(value, Some(limit), None);
            right -= plan.width;
            font.render(fb, if highlighted { WHITE } else { GRAY04 }, &plan, pt!(right, y));
            right -= gap;
            if let Some(fraction) = self.meter {
                let start = left + label.width.max(room / 4) + gap;
                let end = right.min(left + room / 2);
                if end > start + gap {
                    let y = r.center().y;
                    let h = scale_by_dpi(8., dpi) as i32;
                    let used = ((end-start) as f32 * (1.0 - fraction)).round() as i32;
                    fb.draw_rectangle(&rect![start,y-h,end,y+h], GRAY11);
                    if used > 0 {
                        fb.draw_rectangle(&rect![start,y-h,start+used,y+h], BLACK);
                    }
                }
            }
        }
        let plan = font.plan(&self.text, Some(right - left), None);
        font.render(fb, ink, &plan, pt!(left, y));
    }

    pub(super) fn with_meter(mut self, fraction: f32) -> Self {
        self.meter = Some(fraction.clamp(0.,1.));
        self
    }

    pub fn with_value(mut self, value: String) -> Self {
        self.value = Some(value);
        self
    }

    pub fn with_hold_event(mut self, event: impl Fn(Point) -> Event + 'static) -> Self {
        self.hold_event = Some(Box::new(event));
        self
    }

    pub fn disabled(mut self, value: bool) -> Button {
        self.disabled = value;
        self
    }
}

impl View for Button {
    fn handle_event(&mut self, evt: &Event, _hub: &Hub, bus: &mut Bus, rq: &mut RenderQueue, _context: &mut Context) -> bool {
        match *evt {
            Event::Device(DeviceEvent::Finger { status, position, .. }) if !self.disabled => {
                match status {
                    FingerStatus::Down if self.rect.includes(position) => {
                        self.active = true;
                        rq.add(RenderData::new(self.id, self.rect, UpdateMode::Fast));
                        true
                    },
                    FingerStatus::Up if self.active => {
                        self.active = false;
                        rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
                        true
                    },
                    _ => false,
                }
            },
            Event::Gesture(GestureEvent::Tap(center)) if self.rect.includes(center) => {
                if !self.disabled {
                    bus.push_back(self.event.clone());
                }
                true
            },
            Event::Gesture(GestureEvent::HoldFingerShort(center, _))
                if !self.disabled && self.rect.includes(center) => {
                if let Some(event) = &self.hold_event {
                    self.active = false;
                    rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
                    bus.push_back(event(center));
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

        if let Appearance::Row(mark) = self.appearance {
            return self.render_row(mark, fb, fonts);
        }
        if matches!(self.appearance, Appearance::CalculatorKey) {
            use crate::color::{BLACK, WHITE, GRAY12, GRAY14};
            let number = self.text == "." || self.text.parse::<u8>().is_ok();
            let (paper,ink) = if self.active != (matches!(self.text.as_str(), "=" | "Save")) { (BLACK, WHITE) }
                else if number { (WHITE, BLACK) }
                else if matches!(self.text.as_str(), "+"|"−"|"×"|"÷"|"DEG"|"RAD") { (GRAY12,BLACK) }
                else { (GRAY14, BLACK) };
            let radius = scale_by_dpi(23.,dpi) as i32;
            fb.draw_rounded_rectangle_with_border(&self.rect,&CornerSpec::Uniform(radius),
                &BorderSpec { thickness: if number { 2 } else { 0 }, color: GRAY12 },&paper);
            let mut style = NORMAL_STYLE;
            style.size = if number { 605 } else { 505 };
            let font = font_from_style(fonts,&style,dpi);
            let plan = font.plan(&self.text,Some(self.rect.width() as i32 - 8),None);
            let center = self.rect.center();
            font.render(fb,ink,&plan,pt!(center.x-plan.width/2,center.y+font.x_heights.1 as i32/2));
            return;
        }
        let scheme = if self.active {
            TEXT_INVERTED_HARD
        } else {
            TEXT_NORMAL
        };
        let toolbar = matches!(self.appearance, Appearance::Toolbar);
        let foreground = if self.disabled && !toolbar { scheme[2] } else { scheme[1] };
        if toolbar {
            let r = self.rect;
            fb.draw_rectangle(&r, scheme[0]);
            let (color, thickness) = if self.disabled { (scheme[1], 6.0) } else { (crate::color::GRAY11, 2.0) };
            let y = r.max.y - scale_by_dpi(thickness, dpi) as i32;
            fb.draw_rectangle(&rect![r.min.x, y, r.max.x, r.max.y], color);
        } else {
            let radius = scale_by_dpi(BORDER_RADIUS_LARGE, dpi) as i32;
            let thickness = scale_by_dpi(THICKNESS_MEDIUM, dpi) as u16;
            fb.draw_rounded_rectangle_with_border(&self.rect, &CornerSpec::Uniform(radius),
                &BorderSpec { thickness, color: foreground }, &scheme[0]);
        }

        let font = font_from_style(fonts, &NORMAL_STYLE, dpi);
        let x_height = font.x_heights.0 as i32;
        let padding = font.em() as i32;
        let width = self.rect.width() as i32;
        let y = self.rect.max.y - (self.rect.height() as i32 - x_height) / 2;

        if let Some(value) = &self.value {
            let split = width / 2;
            let title = font.plan(&self.text, Some(split - padding * 2), None);
            let value = font.plan(value, Some(width - split - padding), None);
            font.render(fb, foreground, &title, pt!(self.rect.min.x + padding, y));
            font.render(fb, foreground, &value, pt!(self.rect.max.x - padding - value.width, y));
        } else {
            let plan = font.plan(&self.text, Some(width - padding), None);
            let x = self.rect.min.x + (width - plan.width) / 2;
            font.render(fb, foreground, &plan, pt!(x, y));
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
