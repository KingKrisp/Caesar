use std::io::{BufRead, Write};
use std::os::fd::FromRawFd;
use std::mem;
use std::thread;
use plato_core::framebuffer::{Pixmap, transform_dither_g16, transform_dither_g2};
use std::sync::mpsc;
use std::collections::VecDeque;
use std::path::Path;
use std::time::Duration;
use plato_core::anyhow::{Error, Context as ResultExt};
use plato_core::chrono::Local;
use plato_core::framebuffer::{Framebuffer, UpdateMode};
use plato_core::input::{DeviceEvent, FingerStatus, ButtonCode, ButtonStatus};
use plato_core::view::{View, Event, ViewId, EntryId, AppCmd};
use plato_core::view::{process_render_queue, wait_for_all, handle_event, RenderQueue, RenderData};
use plato_core::view::home::Home;
use plato_core::view::reader::Reader;
use plato_core::view::notification::Notification;
use plato_core::view::frontlight::FrontlightWindow;
use plato_core::view::menu::Menu;
use plato_core::view::intermission::Intermission;
use plato_core::view::dictionary::Dictionary;
use plato_core::view::calculator::Calculator;
use plato_core::view::sketch::Sketch;
use plato_core::view::gallery::Gallery;
use plato_core::view::notes::Notes;
use plato_core::view::preferences::Preferences;
use plato_core::settings::controls::{Binding, multitap_action};
use plato_core::view::common::system_action;
use plato_core::view::touch_events::TouchEvents;
use plato_core::view::rotation_values::RotationValues;
use plato_core::view::common::{locate, locate_by_id, transfer_notifications, overlapping_rectangle};
use plato_core::view::common::{toggle_input_history_menu, toggle_keyboard_layout_menu};
use plato_core::helpers::{load_toml, save_toml};
use plato_core::settings::{Settings, SETTINGS_PATH, IntermKind};
use plato_core::geom::{Rectangle, Axis};
use plato_core::color::Color;
use plato_core::gesture::{GestureEvent, parse_gesture_events};
use plato_core::device::CURRENT_DEVICE;
use plato_core::battery::{Battery, FakeBattery};
use plato_core::frontlight::{Frontlight, LightLevels};
use plato_core::lightsensor::LightSensor;
use plato_core::library::Library;
use plato_core::font::Fonts;
use plato_core::context::Context;
use plato_core::pt;

pub const APP_NAME: &str = "Caesar";
const DEFAULT_ROTATION: i8 = 3;

const CLOCK_REFRESH_INTERVAL: Duration = Duration::from_secs(60);

pub fn build_context(fb: Box<dyn Framebuffer>) -> Result<Context, Error> {
    let settings = load_toml::<Settings, _>(SETTINGS_PATH)?;
    let library_settings = &settings.libraries[settings.selected_library];
    let library = Library::from_settings(library_settings)?;

    let battery = Box::new(FakeBattery::new()) as Box<dyn Battery>;
    let frontlight = Box::new(LightLevels::default()) as Box<dyn Frontlight>;
    let lightsensor = Box::new(0u16) as Box<dyn LightSensor>;
    let fonts = Fonts::load()?;

    Ok(Context::new(fb, None, library, settings,
                    fonts, battery, frontlight, lightsensor))
}

// The simulator owns the window. Keep Caesar logs out of the binary frame stream.
fn display_pipe() -> std::io::Result<std::fs::File> {
    unsafe {
        let fd = libc::dup(1);
        if fd < 0 { return Err(std::io::Error::last_os_error()); }
        let output = std::fs::File::from_raw_fd(fd);
        if libc::dup2(2, 1) < 0 { return Err(std::io::Error::last_os_error()); }
        Ok(output)
    }
}

struct FBCanvas {
    output: std::fs::File,
    pixels: Pixmap,
    panel: Pixmap,
    monochrome: bool,
    dithered: bool,
    inverted: bool,
    rotation: i8,
}

impl Framebuffer for FBCanvas {
    fn draw_mask(&mut self, origin: plato_core::geom::Point, width: usize, data: &[u8], color: Color) {
        self.pixels.draw_mask(origin,width,data,color);
    }

    fn draw_rectangle(&mut self, rect: &Rectangle, color: Color) {
        self.pixels.draw_rectangle(rect,color);
    }

    fn draw_framed_pixmap(&mut self, pixmap: &Pixmap, rect: &Rectangle, pt: plato_core::geom::Point) {
        self.pixels.draw_framed_pixmap(pixmap,rect,pt);
    }

    fn set_pixel(&mut self, x: u32, y: u32, color: Color) {
        self.pixels.set_pixel(x, y, color);
    }

    fn set_blended_pixel(&mut self, x: u32, y: u32, color: Color, alpha: f32) {
        self.pixels.set_blended_pixel(x, y, color, alpha);
    }

    fn invert_region(&mut self, rect: &Rectangle) {
        if let Some(r) = self.rect().intersection(rect) { self.pixels.invert_region(&r); }
    }

    fn shift_region(&mut self, rect: &Rectangle, drift: u8) {
        if let Some(r) = self.rect().intersection(rect) { self.pixels.shift_region(&r, drift); }
    }

    fn update(&mut self, rect: &Rectangle, mode: UpdateMode) -> Result<u32, Error> {
        let mono = self.monochrome || mode == UpdateMode::FastMono;
        if let Some(r) = self.rect().intersection(rect) {
            for y in r.min.y as u32..r.max.y as u32 {
                for x in r.min.x as u32..r.max.x as u32 {
                    let c = self.pixels.get_pixel(x, y);
                    let v = match (self.dithered, mono) {
                        (true, true) => transform_dither_g2(x, y, c).gray(),
                        (true, false) => transform_dither_g16(x, y, c).gray(),
                        (false, true) => if c.gray() >= 128 { 255 } else { 0 },
                        _ => ((c.gray() as u16 + 8) / 17 * 17) as u8,
                    };
                    self.panel.set_pixel(x, y, Color::Gray(if self.inverted { 255-v } else { v }));
                }
            }
        }
        let refresh = match mode {
            UpdateMode::Full => 0, UpdateMode::Partial => 1, UpdateMode::Gui => 2, _ => 3,
        };
        self.output.write_all(&[self.rotation as u8, refresh])?;
        self.output.write_all(&self.panel.data)?;
        Ok(Local::now().timestamp_subsec_millis())
    }

    fn wait(&self, _tok: u32) -> Result<i32, Error> { Ok(1) }

    fn save(&self, path: &str) -> Result<(), Error> { self.panel.save(path) }

    fn rotation(&self) -> i8 {
        self.rotation
    }

    fn set_rotation(&mut self, n: i8) -> Result<(u32, u32), Error> {
        let (mut width, mut height) = self.dims();
        if (width < height && n % 2 == 0) || (width > height && n % 2 == 1) {
            mem::swap(&mut width, &mut height);
        }
        self.pixels = Pixmap::new(width, height, 1);
        self.panel = Pixmap::new(width, height, 1);
        self.rotation = n;
        Ok((width, height))
    }

    fn set_monochrome(&mut self, enable: bool) {
        self.monochrome = enable;
    }

    fn set_dithered(&mut self, enable: bool) {
        self.dithered = enable;
    }

    fn set_inverted(&mut self, enable: bool) {
        self.inverted = enable;
    }

    fn monochrome(&self) -> bool {
        self.monochrome
    }

    fn dithered(&self) -> bool {
        self.dithered
    }

    fn inverted(&self) -> bool {
        self.inverted
    }

    fn width(&self) -> u32 {
        self.pixels.width
    }

    fn height(&self) -> u32 {
        self.pixels.height
    }
}

fn main() -> Result<(), Error> {
    let output = display_pipe()?;
    let (width, height) = CURRENT_DEVICE.dims;
    let mut context = build_context(Box::new(FBCanvas {
        output,
        pixels: Pixmap::new(width, height, 1),
        panel: Pixmap::new(width, height, 1),
        monochrome: false, dithered: false, inverted: false, rotation: DEFAULT_ROTATION,
    }))?;

    context.fb.set_inverted(context.settings.inverted);

    if context.settings.import.startup_trigger {
        context.batch_import();
    }

    context.load_dictionaries();
    context.load_keyboard_layouts();

    let (tx, rx) = mpsc::channel();
    let (ty, ry) = mpsc::channel();
    let tx2 = tx.clone();
    thread::spawn(move || parse_gesture_events(&ry, &tx2));

    let mut history: Vec<Box<dyn View>> = Vec::new();
    let mut rq = RenderQueue::new();
    let mut view: Box<dyn View> = Box::new(Home::new(context.fb.rect(), &tx,
                                                     &mut rq, &mut context)?);

    let mut updating = Vec::new();

    if context.settings.frontlight {
        let levels = context.settings.frontlight_levels;
        context.frontlight.set_intensity(levels.intensity);
        context.frontlight.set_warmth(levels.warmth);
    } else {
        context.frontlight.set_warmth(0.0);
        context.frontlight.set_intensity(0.0);
    }

    println!("{} is running on a Kobo {}.", APP_NAME,
                                            CURRENT_DEVICE.model);
    println!("The framebuffer resolution is {} by {}.", context.fb.rect().width(),
                                                        context.fb.rect().height());

    match context.settings.rotation_lock {
        Some(plato_core::settings::RotationLock::Landscape) => { tx.send(Event::Select(EntryId::Rotate(CURRENT_DEVICE.from_canonical(1)))).ok(); },
        Some(plato_core::settings::RotationLock::Portrait) => { tx.send(Event::Select(EntryId::Rotate(CURRENT_DEVICE.from_canonical(0)))).ok(); },
        _ => (),
    }
    let mut bus = VecDeque::with_capacity(4);

    let send = tx.clone();
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if send.send(Event::SimulatorInput(line)).is_err() { return; }
        }
        send.send(Event::Select(EntryId::Quit)).ok();
    });
    // Paint the startup screen before blocking for the first event.
    process_render_queue(view.as_ref(), &mut rq, &mut context, &mut updating);
    use plato_core::view::has_widget;
    let mut deadline = std::time::Instant::now() + CLOCK_REFRESH_INTERVAL;
    'outer: loop {
        // A fixed deadline keeps continuous input from delaying maintenance.
        let now = std::time::Instant::now();
        if now >= deadline {
            deadline = now + CLOCK_REFRESH_INTERVAL;
            if has_widget::<plato_core::view::clock::Clock>(view.as_ref()) {
                tx.send(Event::ClockTick).ok();
            }
        }
        let evt = match rx.recv_timeout(deadline.saturating_duration_since(now)) {
            Ok(event) => event,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if let Event::SimulatorInput(line) = evt {
            if line == "quit" { break 'outer; }
            let fields: Vec<_> = line.split_whitespace().collect();
            let [action, key, x, y, time] = fields.as_slice() else { continue };
            let (Ok(x), Ok(y), Ok(time)) = (x.parse::<i32>(), y.parse::<i32>(), time.parse::<f64>()) else { continue };
            let key = *key;
            let center = pt!(x,y);
            match *action {
                "down" | "move" | "up" => {
                    let status = match *action {
                        "down" => FingerStatus::Down, "up" => FingerStatus::Up, _ => FingerStatus::Motion,
                    };
                    ty.send(DeviceEvent::Finger { id: 0, status, position: center, time }).ok();
                }
                "press" | "release" => {
                    let status = if *action == "release" { ButtonStatus::Released } else { ButtonStatus::Pressed };
                    let button = match key {
                        "b"=>Some(ButtonCode::Backward), "f"=>Some(ButtonCode::Forward),
                        "p"=>Some(ButtonCode::Power), "l"=>Some(ButtonCode::Light),
                        "h"=>Some(ButtonCode::Home), "e"=>Some(ButtonCode::Erase),
                        "g"=>Some(ButtonCode::Highlight), _=>None,
                    };
                    if let Some(code) = button {
                        ty.send(DeviceEvent::Button{code,time,status}).ok();
                    } else if *action == "press" {
                        match key {
                            "[" | "]" => {
                                let delta = if key == "[" { 3 } else { 1 };
                                ty.send(DeviceEvent::RotateScreen((context.display.rotation + delta) % 4)).ok();
                            }
                            "s" => { tx.send(Event::Select(EntryId::TakeScreenshot)).ok(); }
                            "i" => { tx.send(Event::Gesture(GestureEvent::Spread{center, factor:2.0, axis:Axis::Diagonal})).ok(); }
                            "o" => { tx.send(Event::Gesture(GestureEvent::Pinch{center, factor:0.5, axis:Axis::Diagonal})).ok(); }
                            "S" | "P" | "C" => {
                                    if let Some(index) = locate::<Intermission>(view.as_ref()) {
                                        let rect = *view.child(index).rect();
                                        view.children_mut().remove(index);
                                        rq.add(RenderData::expose(rect, UpdateMode::Full));
                                    } else {
                                        view.handle_event(&Event::Suspend, &tx, &mut VecDeque::new(), &mut RenderQueue::new(), &mut context);
                                        let kind = match key {
                                            "S" => IntermKind::Suspend,
                                            "P" => IntermKind::PowerOff,
                                            "C" => IntermKind::Share,
                                            _ => unreachable!(),
                                        };
                                        let interm = Intermission::new(context.fb.rect(), kind, &context);
                                        rq.add(RenderData::new(interm.id(), *interm.rect(), UpdateMode::Full));
                                        view.children_mut().push(Box::new(interm) as Box<dyn View>);
                                    }

                            }
                            _ => (),
                        }
                    }
                }
                _ => (),
            }
        } else {
            match evt {
                Event::Gesture(GestureEvent::MultiTap(points)) => {
                    if let Some(action) = multitap_action(points, context.fb.rect(), &context.settings) {
                        system_action(action, view.id(), &tx, &mut rq, &mut context);
                    }
                },
                Event::Device(DeviceEvent::Button { code: ButtonCode::Light, status: ButtonStatus::Pressed, .. }) => {
                    let action = context.settings.controls.global_action(Binding::GlobalLight);
                    system_action(action, view.id(), &tx, &mut rq, &mut context);
                },
                Event::Open(info) => {
                    let rotation = context.display.rotation;
                    if let Some(n) = match context.settings.rotation_lock {
                        Some(plato_core::settings::RotationLock::Portrait) => Some(CURRENT_DEVICE.from_canonical(0)),
                        Some(plato_core::settings::RotationLock::Landscape) => Some(CURRENT_DEVICE.from_canonical(1)),
                        _ => info.reader.as_ref().and_then(|r| r.rotation.map(|n| CURRENT_DEVICE.from_canonical(n))),
                    } {
                        if n != rotation {
                            if let Ok(dims) = context.fb.set_rotation(n) {
                                context.display.rotation = n;
                                context.display.dims = dims;
                            }
                        }
                    }
                    let path = info.file.path.clone();
                    if let Some(r) = Reader::new(context.fb.rect(), *info, &tx, &mut context) {
                        let mut next_view = Box::new(r) as Box<dyn View>;
                        transfer_notifications(view.as_mut(), next_view.as_mut(), &mut rq, &mut context);
                        history.push(view as Box<dyn View>);
                        view = next_view;
                    } else {
                        if context.display.rotation != rotation {
                            if let Ok(dims) = context.fb.set_rotation(rotation) {
                                context.display.rotation = rotation;
                                context.display.dims = dims;
                            }
                        }
                        handle_event(view.as_mut(), &Event::Invalid(path), &tx, &mut bus, &mut rq, &mut context);
                    }
                },
                Event::OpenHtml(ref html, ref link_uri) => {
                    view.children_mut().retain(|child| !child.is::<Menu>());
                    let r = Reader::from_html(context.fb.rect(), html, link_uri.as_deref(), &tx, &mut context);
                    let mut next_view = Box::new(r) as Box<dyn View>;
                    transfer_notifications(view.as_mut(), next_view.as_mut(), &mut rq, &mut context);
                    history.push(view as Box<dyn View>);
                    view = next_view;
                },
                Event::Select(EntryId::Launch(app_cmd)) => {
                    if view.is::<Notes>() && !view.handle_event(&Event::Save, &tx, &mut bus, &mut rq, &mut context) {
                        process_render_queue(view.as_ref(), &mut rq, &mut context, &mut updating);
                        continue;
                    }
                    view.children_mut().retain(|child| !child.is::<Menu>());
                    let mut next_view: Box<dyn View> = match app_cmd {
                        AppCmd::Gallery => Box::new(Gallery::new(context.fb.rect(), &mut rq, &mut context)),
                        AppCmd::Notes => Box::new(Notes::new(context.fb.rect(), &mut rq, &mut context)),
                        AppCmd::Settings => Box::new(Preferences::new(context.fb.rect(), &mut rq, &mut context)),
                        AppCmd::Sketch => {
                            Box::new(Sketch::new(context.fb.rect(), &mut rq, &mut context))
                        },
                        AppCmd::Calculator => {
                            match Calculator::new(context.fb.rect(), &tx, &mut rq, &mut context) {
                                Ok(calculator) => Box::new(calculator),
                                Err(err) => {
                                    rq.add(RenderData::new(view.id(), *view.rect(), UpdateMode::Gui));
                                    tx.send(Event::Notify(format!("Calculator unavailable: {}", err))).ok();
                                    continue;
                                }
                            }
                        },
                        AppCmd::Dictionary { ref query, ref language } => {
                            Box::new(Dictionary::new(context.fb.rect(), query, language, &tx, &mut rq, &mut context))
                        },
                        AppCmd::TouchEvents => {
                            Box::new(TouchEvents::new(context.fb.rect(), &mut rq, &mut context))
                        },
                        AppCmd::RotationValues => {
                            Box::new(RotationValues::new(context.fb.rect(), &mut rq, &mut context))
                        },
                    };
                    transfer_notifications(view.as_mut(), next_view.as_mut(), &mut rq, &mut context);
                    history.push(view as Box<dyn View>);
                    view = next_view;
                },
                Event::Back => {
                    if let Some(v) = history.pop() {
                        view = v;
                        if view.is::<Home>() && context.settings.rotation_lock.is_none() {
                            if context.display.rotation % 2 != 1 {
                                if let Ok(dims) = context.fb.set_rotation(DEFAULT_ROTATION) {
                                    context.display.rotation = DEFAULT_ROTATION;
                                    context.display.dims = dims;
                                }
                            }
                        }
                        if *view.rect() != context.fb.rect() { view.resize(context.fb.rect(), &tx, &mut rq, &mut context); }
                        view.handle_event(&Event::Reseed, &tx, &mut bus, &mut rq, &mut context);
                    }
                },
                Event::Select(EntryId::QuickSettings) | Event::Show(ViewId::Frontlight) => {
                    if let Some(index) = locate::<FrontlightWindow>(view.as_ref()) {
                        let old = *view.child(index).rect();
                        view.children_mut().remove(index);
                        rq.add(RenderData::expose(old, UpdateMode::Gui));
                    }
                    let flw = FrontlightWindow::new(&mut context);
                    rq.add(RenderData::new(flw.id(), *flw.rect(), UpdateMode::Gui));
                    view.children_mut().push(Box::new(flw) as Box<dyn View>);
                },
                Event::ToggleFrontlight => {
                    context.set_frontlight(!context.settings.frontlight);
                    handle_event(view.as_mut(), &Event::ToggleFrontlight, &tx, &mut bus, &mut rq, &mut context);
                },
                Event::ToggleInputHistoryMenu(id, rect) => {
                    toggle_input_history_menu(view.as_mut(), id, rect, None, &mut rq, &mut context);
                },
                Event::ToggleNear(ViewId::KeyboardLayoutMenu, rect) => {
                    toggle_keyboard_layout_menu(view.as_mut(), rect, None, &mut rq, &mut context);
                },
                Event::Close(ViewId::Frontlight) => {
                    if let Some(index) = locate::<FrontlightWindow>(view.as_ref()) {
                        let rect = *view.child(index).rect();
                        view.children_mut().remove(index);
                        if view.is::<Preferences>() {
                            view.handle_event(&Event::Reseed, &tx, &mut bus, &mut rq, &mut context);
                        } else {
                            handle_event(view.as_mut(), &Event::ToggleFrontlight, &tx, &mut bus, &mut rq, &mut context);
                        }
                        rq.add(RenderData::expose(rect, UpdateMode::Gui));
                    }
                },
                Event::Close(id) => {
                    if let Some(index) = locate_by_id(view.as_ref(), id) {
                        let rect = overlapping_rectangle(view.child(index));
                        rq.add(RenderData::expose(rect, UpdateMode::Gui));
                        view.children_mut().remove(index);
                    }
                },
                Event::Select(EntryId::SystemInfo) => {
                    view.children_mut().retain(|child| !child.is::<Menu>());
                    let r = Preferences::system_info(context.fb.rect(), &mut rq, &mut context);
                    let mut next_view = Box::new(r) as Box<dyn View>;
                    transfer_notifications(view.as_mut(), next_view.as_mut(), &mut rq, &mut context);
                    history.push(view as Box<dyn View>);
                    view = next_view;
                },
                Event::Select(EntryId::Rotate(n)) if n != context.display.rotation && view.might_rotate() => {
                    wait_for_all(&mut updating, &mut context);
                    if let Ok(dims) = context.fb.set_rotation(n) {
                        context.display.rotation = n;
                        let fb_rect = Rectangle::from(dims);
                        if context.display.dims != dims {
                            context.display.dims = dims;
                            view.resize(fb_rect, &tx, &mut rq, &mut context);
                        }
                    }
                },
                Event::Select(EntryId::SetButtonScheme(button_scheme)) => {
                    context.settings.button_scheme = button_scheme;
                },
                Event::Select(EntryId::ToggleInverted) => {
                    context.fb.toggle_inverted();
                    context.settings.inverted = context.fb.inverted();
                    if let Some(index) = locate::<FrontlightWindow>(view.as_ref()) {
                        view.child_mut(index).downcast_mut::<FrontlightWindow>().unwrap().refresh(&mut rq, &mut context);
                    }
                    rq.add(RenderData::new(view.id(), context.fb.rect(), UpdateMode::Gui));
                },
                Event::Select(EntryId::TakeScreenshot) => {
                    let msg = match plato_core::captures::save_screenshot(&context) {
                        Err(e) => format!("Couldn’t save screenshot: {}.", e),
                        Ok(path) => format!("Saved {}.", path.display()),
                    };
                    let notif = Notification::new(msg, &tx, &mut rq, &mut context);
                    view.children_mut().push(Box::new(notif) as Box<dyn View>);
                },
                Event::Notify(msg) => {
                    let notif = Notification::new(msg, &tx, &mut rq, &mut context);
                    view.children_mut().push(Box::new(notif) as Box<dyn View>);
                },
                Event::Device(DeviceEvent::NetUp) |
                Event::CheckFetcher(..) |
                Event::FetcherAddDocument(..) |
                Event::FetcherRemoveDocument(..) |
                Event::FetcherSearch { .. } if !view.is::<Home>() => {
                    if let Some(home) = history.get_mut(0).filter(|view| view.is::<Home>()) {
                        let (tx, _rx) = mpsc::channel();
                        home.handle_event(&evt, &tx, &mut VecDeque::new(), &mut RenderQueue::new(), &mut context);
                    }
                },
                Event::SetWifi(_) | Event::Device(DeviceEvent::NetUp) => {
                    context.online = false;
                },
                Event::Device(DeviceEvent::RotateScreen(n)) => {
                    tx.send(Event::Select(EntryId::Rotate(n))).ok();
                },
                Event::Select(EntryId::Quit) => {
                    break 'outer;
                },
                _ => {
                    handle_event(view.as_mut(), &evt, &tx, &mut bus, &mut rq, &mut context);
                },
            }
        }

        process_render_queue(view.as_ref(), &mut rq, &mut context, &mut updating);

        while let Some(ce) = bus.pop_front() {
            tx.send(ce).ok();
        }
    }

    if !history.is_empty() {
        let (tx, _rx) = mpsc::channel();
        view.handle_event(&Event::Back, &tx, &mut VecDeque::new(), &mut RenderQueue::new(), &mut context);
        while let Some(mut view) = history.pop() {
            view.handle_event(&Event::Back, &tx, &mut VecDeque::new(), &mut RenderQueue::new(), &mut context);
        }
    }

    if context.settings.frontlight {
        context.settings.frontlight_levels = context.frontlight.levels();
    }

    context.library.flush();

    let path = Path::new(SETTINGS_PATH);
    save_toml(&context.settings, path).context("can't save settings")?;

    Ok(())
}
