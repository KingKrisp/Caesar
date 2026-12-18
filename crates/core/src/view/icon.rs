use std::path::Path;
use fxhash::FxHashMap;
use lazy_static::lazy_static;
use crate::device::CURRENT_DEVICE;
use crate::framebuffer::{Framebuffer, Pixmap, UpdateMode};
use super::{View, Event, Hub, Bus, Id, ID_FEEDER, RenderQueue, RenderData, ViewId, Align};
use crate::gesture::GestureEvent;
use crate::input::{DeviceEvent, FingerStatus};
use crate::document::pdf::PdfOpener;
use crate::color::{Color, TEXT_NORMAL, TEXT_INVERTED_HARD};
use crate::unit::scale_by_dpi_raw;
use crate::geom::{Rectangle, CornerSpec, CycleDir};
use crate::font::Fonts;
use crate::context::Context;

const ICON_SCALE: f32 = 1.0 / 32.0;

lazy_static! {
    pub static ref ICONS_PIXMAPS: FxHashMap<&'static str, Pixmap> = {
        let mut m = FxHashMap::default();
        let scale = scale_by_dpi_raw(ICON_SCALE, CURRENT_DEVICE.dpi);
        let dir = Path::new("icons");
        for name in ["home", "search", "back", "frontlight", "frontlight-disabled", "menu",
                     "angle-left", "angle-right", "angle-left-small", "angle-right-small",
                     "return", "shift", "combine", "alternate", "delete-backward", "delete-forward",
                     "move-backward", "move-backward-short", "move-forward", "move-forward-short",
                     "close",  "check_mark-small", "check_mark", "check_mark-large", "bullet",
                     "arrow-left", "arrow-right", "angle-down", "angle-up", "crop", "toc", "font_family",
                     "font_size", "line_height", "align-justify", "align-left", "align-right",
                     "align-center", "margin", "plug", "cover", "enclosed_menu", "contrast", "gray"].iter().cloned() {
            let path = dir.join(&format!("{}.svg", name));
            let doc = PdfOpener::new().and_then(|o| o.open(path)).unwrap();
            let pixmap = doc.page(0).and_then(|p| p.pixmap(scale, 1)).unwrap();
            m.insert(name, pixmap);
        }
        // Built in so existing readers do not need a new icons directory.
        let size = (1792.0 * scale).round() as u32;
        let u = |n: i32| (n as f32 * size as f32 / 56.0).round() as i32;
        let point = |x, y| crate::geom::Point::new(u(x), u(y));
        let (ink, paper) = (crate::color::BLACK, crate::color::WHITE);
        for name in ["moon", "add-preset", "bulb", "bulb-off", "sliders", "books", "gear", "book-open"] {
            let mut image = Pixmap::new(size, size, 1);
            image.clear(paper);
            let stroke = u(2).max(1) as f32;
            match name {
                "sliders" => {
                    for (x, y) in [(19,12), (37,28), (23,44)] {
                        image.draw_segment(point(6,y),point(50,y),stroke,stroke,ink);
                        image.draw_disk(point(x,y),u(8),paper);
                        image.draw_disk(point(x,y),u(6),ink);
                        image.draw_disk(point(x,y),u(3),paper);
                    }
                },
                "book-open" => {
                    for side in [-1, 1] {
                        let outer = 28 + 22 * side;
                        for y in [9, 42] {
                            image.draw_segment(point(28,y+4),point(outer,y),stroke,stroke,ink);
                        }
                        image.draw_segment(point(outer,9),point(outer,42),stroke,stroke,ink);
                    }
                    image.draw_segment(point(28,13),point(28,46),stroke,stroke,ink);
                },
                "books" => {
                    for (x,y) in [(9,10),(20,6),(30,14)] {
                        image.draw_segment(point(x,y),point(x,47),stroke*1.6,stroke*1.6,ink);
                    }
                    image.draw_segment(point(39,10),point(48,46),stroke*1.6,stroke*1.6,ink);
                },
                "gear" => {
                    for i in 0..8 {
                        let (sin,cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                        let radial = |r:f32| point(28+(r*cos).round() as i32,28+(r*sin).round() as i32);
                        image.draw_segment(radial(17.),radial(21.),stroke*2.,stroke*2.,ink);
                    }
                    for (r,color) in [(20,ink),(15,paper),(10,ink),(6,paper)] {
                        image.draw_disk(point(28,28),u(r),color);
                    }
                },
                "moon" => {
                    image.draw_disk(point(26, 30), u(22), ink);
                    image.draw_disk(point(35, 21), u(20), paper);
                },
                "add-preset" => {
                    image.draw_segment(point(9,28), point(47,28), stroke, stroke, ink);
                    image.draw_segment(point(28,9), point(28,47), stroke, stroke, ink);
                },
                _ => {
                    image.draw_disk(point(28,21), u(17), ink);
                    if name == "bulb-off" { image.draw_disk(point(28,21), u(13), paper); }
                    for y in [40, 46, 52] {
                        let half = if y == 52 { 4 } else { 8 };
                        image.draw_segment(point(28-half,y), point(28+half,y), stroke, stroke, ink);
                    }
                    if name == "bulb-off" {
                        image.draw_segment(point(5,5), point(50,50), stroke*2., stroke*2., paper);
                        image.draw_segment(point(5,5), point(50,50), stroke, stroke, ink);
                    }
                },
            }
            m.insert(name, image);
        }
        m
    };
}

pub struct Icon {
    id: Id,
    pub rect: Rectangle,
    children: Vec<Box<dyn View>>,
    pub name: String,
    background: Color,
    align: Align,
    corners: Option<CornerSpec>,
    event: Event,
    pub active: bool,
    page_hold: bool,
    capsule: bool,
    caption: Option<&'static str>,
}

impl Icon {
    pub fn new(name: &str, rect: Rectangle, event: Event) -> Icon {
        Icon {
            id: ID_FEEDER.next(),
            rect,
            children: Vec::new(),
            name: name.to_string(),
            background: TEXT_NORMAL[0],
            align: Align::Center,
            corners: None,
            event,
            active: false,
            page_hold: true,
            capsule: false, caption: None,
        }
    }

    pub fn navigation_name(dir: CycleDir) -> &'static str {
        match dir {
            CycleDir::Previous => "arrow-left",
            CycleDir::Next => "arrow-right",
        }
    }

    pub fn navigation(rect: Rectangle, dir: CycleDir, event: fn(CycleDir) -> Event) -> Self {
        Self::new(Self::navigation_name(dir), rect, event(dir)).capsule()
    }

    pub fn capsule(mut self) -> Self {
        self.capsule = true;
        self
    }

    pub fn caption(mut self, caption: &'static str) -> Self {
        self.caption = Some(caption);
        self
    }

    pub fn without_page_hold(mut self) -> Self {
        self.page_hold = false;
        self
    }

    pub fn background(mut self, background: Color) -> Icon {
        self.background = background;
        self
    }

    pub fn align(mut self, align: Align) -> Icon {
        self.align = align;
        self
    }

    pub fn corners(mut self, corners: Option<CornerSpec>) -> Icon {
        self.corners = corners;
        self
    }
}

impl View for Icon {
    fn handle_event(&mut self, evt: &Event, hub: &Hub, bus: &mut Bus, rq: &mut RenderQueue, _context: &mut Context) -> bool {
        match *evt {
            Event::Device(DeviceEvent::Finger { status, position, .. }) => {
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
                bus.push_back(self.event.clone());
                true
            },
            Event::Gesture(GestureEvent::HoldFingerShort(center, ..)) if self.rect.includes(center) => {
                match self.event {
                    Event::Page(dir) if self.page_hold => bus.push_back(Event::Chapter(dir)),
                    Event::Show(ViewId::Frontlight) => {
                        hub.send(Event::ToggleFrontlight).ok();
                    },
                    Event::Show(ViewId::MarginCropper) => {
                        bus.push_back(Event::ToggleNear(ViewId::MarginCropperMenu, self.rect));
                    },
                    Event::History(dir, false) => {
                        bus.push_back(Event::History(dir, true));
                    },
                    _ => (),
                }
                true
            },
            _ => false,
        }
    }

    fn render(&self, fb: &mut dyn Framebuffer, _rect: Rectangle, _fonts: &mut Fonts) {
        let scheme = if self.active {
            TEXT_INVERTED_HARD
        } else {
            TEXT_NORMAL
        };

        if self.capsule || self.caption.is_some() {
            let r = self.rect;
            let c = r.center();
            let h = r.height() as i32;
            let fg = scheme[1];
            if let Some(caption) = self.caption {
                super::surface::card(fb,r,self.active);
                let mut style = crate::font::NORMAL_STYLE;
                style.size = 383;
                let font = crate::font::font_from_style(_fonts,&style,CURRENT_DEVICE.dpi);
                let plan = font.plan(caption,Some(r.width() as i32 - h/6),None);
                font.render(fb,fg,&plan,pt!(c.x-plan.width/2,c.y+h/5+font.x_heights.1 as i32/2));
                let y = c.y-h/8;
                if self.name == "font_size" {
                    let mut title = crate::font::MD_KIND;
                    title.size = 670;
                    let f = crate::font::font_from_style(_fonts,&title,CURRENT_DEVICE.dpi);
                    let aa = f.plan("Aa",None,None);
                    f.render(fb,fg,&aa,pt!(c.x-aa.width/2,y+f.x_heights.1 as i32/2));
                } else {
                    let icon = &ICONS_PIXMAPS[&self.name[..]];
                    fb.draw_blended_pixmap(icon,pt!(c.x-icon.width as i32/2,y-icon.height as i32/2),fg);
                }
            } else {
                fb.draw_rectangle(&r,crate::color::WHITE);
                let radius = h.min(r.width() as i32)*7/20;
                fb.draw_disk(c,radius,if self.active {crate::color::BLACK} else {crate::color::GRAY14});
                if self.name == "menu" {
                    for x in [-1,0,1] { fb.draw_disk(pt!(c.x+x*radius/3,c.y),(radius/12).max(2),fg); }
                } else {
                    let name = match self.name.as_str() {
                        "back" | "arrow-left" => "angle-left",
                        "arrow-right" => "angle-right",
                        name => name,
                    };
                    let icon = &ICONS_PIXMAPS[name];
                    fb.draw_blended_pixmap(icon,pt!(c.x-icon.width as i32/2,c.y-icon.height as i32/2),fg);
                }
            }
            return;
        }
        let pixmap = ICONS_PIXMAPS.get(&self.name[..]).unwrap();
        let dx = self.align.offset(pixmap.width as i32, self.rect.width() as i32);
        let dy = (self.rect.height() as i32 - pixmap.height as i32) / 2;
        let pt = self.rect.min + pt!(dx, dy);

        let background = if self.active {
            scheme[0]
        } else {
            self.background
        };

        if let Some(ref cs) = self.corners {
            fb.draw_rounded_rectangle(&self.rect, cs, background);
        } else {
            fb.draw_rectangle(&self.rect, background);
        }

        fb.draw_blended_pixmap(pixmap, pt, scheme[1]);
    }

    fn resize(&mut self, rect: Rectangle, _hub: &Hub, _rq: &mut RenderQueue, _context: &mut Context) {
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
