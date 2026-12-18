use chrono::{Local, DateTime};
use crate::device::CURRENT_DEVICE;
use crate::framebuffer::{Framebuffer, UpdateMode};
use super::{View, ViewId, Event, Hub, Bus, Id, ID_FEEDER, RenderQueue, RenderData};
use crate::gesture::GestureEvent;
use crate::font::{Fonts, font_from_style, NORMAL_STYLE};
use crate::color::{BLACK, WHITE};
use crate::geom::{Rectangle};
use crate::context::Context;

pub struct Clock {
    id: Id,
    rect: Rectangle,
    children: Vec<Box<dyn View>>,
    format: String,
    time: DateTime<Local>,
}

impl Clock {
    pub fn new(rect: &mut Rectangle, context: &mut Context) -> Clock {
        let time = now();
        let format = context.settings.time_format.clone();
        let font = font_from_style(&mut context.fonts, &NORMAL_STYLE, CURRENT_DEVICE.dpi);
        let width = font.plan(&time.format(&format).to_string(), None, None).width + font.em() as i32;
        rect.min.x = rect.max.x - width;
        Clock {
            id: ID_FEEDER.next(),
            rect: *rect,
            children: Vec::new(),
            format,
            time,
        }
    }

    pub fn update(&mut self, rq: &mut RenderQueue) {
        let now = now();
        if now.format(&self.format).to_string() == self.time.format(&self.format).to_string() {
            return;
        }
        self.time = now;
        rq.add(RenderData::new(self.id, self.rect, UpdateMode::Gui));
    }
}

impl View for Clock {
    fn handle_event(&mut self, evt: &Event, _hub: &Hub, bus: &mut Bus, rq: &mut RenderQueue, _context: &mut Context) -> bool {
        match *evt {
            Event::ClockTick => {
                self.update(rq);
                true
            },
            Event::Gesture(GestureEvent::Tap(center)) if self.rect.includes(center) => {
                bus.push_back(Event::ToggleNear(ViewId::ClockMenu, self.rect));
                true
            },
            _ => false,
        }
    }

    fn render(&self, fb: &mut dyn Framebuffer, _rect: Rectangle, fonts: &mut Fonts) {
        let dpi = CURRENT_DEVICE.dpi;
        let font = font_from_style(fonts, &NORMAL_STYLE, dpi);
        let plan = font.plan(&self.time.format(&self.format).to_string(), None, None);
        let dx = (self.rect.width() as i32 - plan.width) / 2;
        let dy = (self.rect.height() as i32 - font.x_heights.0 as i32) / 2;
        let pt = pt!(self.rect.min.x + dx, self.rect.max.y - dy);

        fb.draw_rectangle(&self.rect, WHITE);
        font.render(fb, BLACK, &plan, pt);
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

#[cfg(not(target_arch = "arm"))]
static OFFSET: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

pub(crate) fn now() -> DateTime<Local> {
    let time = Local::now();
    #[cfg(not(target_arch = "arm"))]
    let time = time + chrono::Duration::seconds(OFFSET.load(std::sync::atomic::Ordering::Relaxed));
    time
}

pub(super) fn set_time(minutes: u32, _context: &Context) -> Result<(), &'static str> {
    let target = now().date_naive().and_hms_opt(minutes / 60, minutes % 60, 0)
        .and_then(|t| t.and_local_timezone(Local).earliest())
        .ok_or("Invalid local time")?;
    #[cfg(target_arch = "arm")]
    {
        let ts = libc::timespec {
            tv_sec: target.timestamp().try_into().map_err(|_| "Time out of range")?,
            tv_nsec: 0,
        };
        if unsafe { libc::clock_settime(libc::CLOCK_REALTIME, &ts) } != 0 {
            return Err("Could not set the Kobo clock");
        }
        if _context.rtc.as_ref().is_none_or(|rtc| rtc.sync_time().is_err()) {
            return Err("Time set, but it may reset on restart");
        }
    }
    #[cfg(not(target_arch = "arm"))]
    OFFSET.store(target.timestamp() - Local::now().timestamp(), std::sync::atomic::Ordering::Relaxed);
    Ok(())
}
