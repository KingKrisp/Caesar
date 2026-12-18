use super::*;

#[derive(Clone, Copy)]
pub(super) struct Range {
    hint: &'static str,
    min: f32,
    max: f32,
    integer: bool,
    clock: bool,
    scale: f32,
}

pub(super) fn range(p: Preference) -> Option<Range> {
    use Preference::*;
    let (hint, min, max, integer) = match p {
        SetTime => ("24-hour · HH:MM", 0., 2359., true),
        Refresh | RefreshInverted => ("1–255 pages · 0 for never", 0., 255., true),
        Sleep => ("Minutes up to 1440 · 0 for never", 0., 1440., false),
        PowerOff => ("Days up to 365 · 0 for never", 0., 365., false),
        FontSize => ("5–40 points", 5., 40., false),
        Margin => ("0–30 mm", 0., 30., true),
        LineHeight => ("0.8–3×", 0.8, 3., false),
        StripWidth | CornerWidth => ("5–45 percent", 5., 45., false),
        _ => return None,
    };
    Some(Range {
        hint,
        min,
        max,
        integer,
        clock: p == SetTime,
        scale: if matches!(p, StripWidth | CornerWidth) {
            50.
        } else {
            1.
        },
    })
}

impl Range {
    fn display(self, text: &str) -> String {
        if self.clock {
            let digits = format!("{text:–<4}");
            let mut chars = digits.chars();
            return format!("{}:{}", chars.by_ref().take(2).collect::<String>(), chars.collect::<String>());
        }
        if text.is_empty() { "—".into() } else { text.into() }
    }

    fn parse(self, text: &str) -> Option<f32> {
        if self.clock {
            if text.len() != 4 || !text.bytes().all(|b| b.is_ascii_digit()) { return None; }
            let n = text.parse::<u32>().ok()?;
            return (n / 100 < 24 && n % 100 < 60).then_some((n / 100 * 60 + n % 100) as f32);
        }
        let n = text.parse::<f32>().ok()?;
        ((self.min..=self.max).contains(&n) && (!self.integer || n.fract() == 0.))
            .then_some(n / self.scale)
    }
}

#[derive(Default)]
pub(super) struct Editor {
    text: String,
    replace: bool,
}

impl Preferences {
    pub(super) fn begin_input(&mut self, p: Preference, context: &Context) {
        if p == Preference::SetTime {
            self.editor = Editor { text: super::super::clock::now().format("%H%M").to_string(), replace: true };
        } else if let (Some(r), Value::Number(n)) = (range(p), p.current(&context.settings)) {
            self.editor = Editor {
                text: ((n * r.scale * 10000.).round() / 10000.).to_string(),
                replace: true,
            };
        }
    }

    pub(super) fn key(&mut self, key: u8, hub: &Hub, rq: &mut RenderQueue, context: &mut Context) {
        let Some(p) = self.choice else { return };
        let Some(r) = range(p) else { return };
        let e = &mut self.editor;
        if key == 12 {
            if let Some(n) = r.parse(&e.text) {
                if r.clock {
                    let result = super::super::clock::set_time(n as u32, context);
                    self.choice = None;
                    self.page = self.return_page;
                    self.rebuild(rq, context);
                    hub.send(Event::ClockTick).ok();
                    if let Err(msg) = result {
                        self.children.push(Box::new(Notification::new(msg.into(), hub, rq, context)));
                    }
                } else {
                    self.apply_value(p, Value::Number(n), hub, rq, context);
                }
            }
            return;
        }
        e.edit(key, r, &mut self.children, rq);
    }
}

impl Editor {
    fn edit(&mut self, key: u8, r: Range, children: &mut [Box<dyn View>], rq: &mut RenderQueue) {
        let e = self;
        if key == 10 && r.integer {
            e.text.clear();
        } else if key == 11 {
            e.text.pop();
        } else if key <= 9 || (key == 10 && !r.integer) {
            if e.replace {
                e.text.clear();
            }
            if e.text.len() < (if r.clock { 4 } else { 8 }) {
                if key < 10 {
                    e.text.push((b'0' + key) as char);
                } else if !e.text.contains('.') {
                    if e.text.is_empty() {
                        e.text.push('0');
                    }
                    e.text.push('.');
                }
            }
        }
        e.replace = false;
        // Keep the status bar and all other keys intact between digits.
        let valid = r.parse(&e.text).is_some();
        let value = r.display(&e.text);
        let mut buttons = children
            .iter_mut()
            .filter_map(|v| v.downcast_mut::<Button>());
        if let Some(field) = buttons.next() {
            field.set_value(value, rq);
        }
        if let Some(save) = buttons.last() {
            if save.disabled == valid {
                save.disabled = !valid;
                save.set_text(if valid { "Save" } else { "Out of range" }, rq);
            }
        }
    }

    pub(super) fn keypad(
        &self,
        r: Range,
        rect: Rectangle,
        top: i32,
        bar: i32,
        children: &mut Vec<Box<dyn View>>,
    ) {
        let h = bar.min((rect.max.y - top) / 6);
        let gap = h / 12;
        let w = (rect.width() as i32 - 4 * gap).min(7 * h) / 3;
        let x = rect.center().x - 3 * w / 2;
        let input = &self.text;
        let valid = r.parse(input).is_some();
        let bounds = rect![x, top, x + 3 * w, top + h];
        let mut field = Button::new(bounds, Event::Back, r.hint.into())
            .list_row(None)
            .disabled(true);
        field = field.with_value(r.display(input));
        children.push(Box::new(field));
        for (i, k) in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 0, 11, 12]
            .into_iter()
            .enumerate()
        {
            let left = x + (i as i32 % 3) * w;
            let y = top + (1 + i as i32 / 3) * h;
            let right = if k == 12 { x + 3 * w } else { left + w };
            let label = match k {
                10 if r.integer => "Clear".into(),
                10 => ".".into(),
                11 => "Delete".into(),
                12 if valid => "Save".into(),
                12 => "Out of range".into(),
                _ => k.to_string(),
            };
            let b = Button::new(
                rect![left + gap, y + gap, right - gap, y + h - gap],
                Event::Select(EntryId::NumberKey(k)),
                label,
            )
            .calculator_key()
            .disabled(k == 12 && !valid);
            children.push(Box::new(b));
        }
    }
}

// Per-book edits use the same keys as Settings, but send a value to the
// open document only. A tap outside the sheet dismisses it without saving.
pub(crate) struct BookPad {
    id: Id,
    kind: ViewId,
    rect: Rectangle,
    children: Vec<Box<dyn View>>,
    editor: Editor,
    range: Range,
}

impl BookPad {
    pub(crate) fn new(screen: Rectangle, kind: ViewId, value: f32, rq: &mut RenderQueue) -> Self {
        let p = match kind {
            ViewId::FontSizeMenu => Preference::FontSize,
            ViewId::LineHeightMenu => Preference::LineHeight,
            ViewId::MarginWidthMenu => Preference::Margin,
            _ => unreachable!(),
        };
        let range = range(p).unwrap();
        let bar = (scale_by_dpi(SMALL_BAR_HEIGHT, CURRENT_DEVICE.dpi) as i32)
            .min(screen.height() as i32 / 8);
        let center = screen.center();
        let half = (screen.width() as i32 / 2 - bar / 4).min(4 * bar);
        let rect = rect![
            center.x - half,
            center.y - 7 * bar / 2 - bar / 6,
            center.x + half,
            center.y + 7 * bar / 2 + bar / 6
        ];
        let editor = Editor {
            text: ((value * 10000.).round() / 10000.).to_string(),
            replace: true,
        };
        let mut children = Vec::new();
        let top = rect.min.y + bar / 6;
        let left = rect.min.x + bar / 3;
        let right = rect.max.x - bar / 3;
        let title = super::super::label::Label::new(
            rect![left, top, right - bar, top + bar],
            p.label().into(),
            super::super::Align::Left(0),
        )
        .panel_title();
        let close = super::super::icon::Icon::new(
            "close",
            rect![right - bar, top, right, top + bar],
            Event::BookNumber(None),
        )
        .capsule();
        children.push(Box::new(title) as Box<dyn View>);
        children.push(Box::new(close));
        editor.keypad(range, rect, top + bar, bar, &mut children);
        let id = ID_FEEDER.next();
        rq.add(RenderData::new(id, rect, UpdateMode::Gui));
        Self {
            id,
            kind,
            rect,
            children,
            editor,
            range,
        }
    }
}

impl View for BookPad {
    fn handle_event(
        &mut self,
        evt: &Event,
        _hub: &Hub,
        bus: &mut Bus,
        rq: &mut RenderQueue,
        _context: &mut Context,
    ) -> bool {
        match *evt {
            Event::Select(EntryId::NumberKey(12)) => {
                if let Some(n) = self.range.parse(&self.editor.text) {
                    bus.push_back(Event::BookNumber(Some(n)));
                }
                true
            }
            Event::Select(EntryId::NumberKey(k)) => {
                self.editor.edit(k, self.range, &mut self.children, rq);
                true
            }
            Event::Gesture(GestureEvent::Tap(pos)) => {
                if !self.rect.includes(pos) {
                    bus.push_back(Event::BookNumber(None));
                }
                true
            }
            Event::Device(DeviceEvent::Finger { .. }) | Event::Gesture(_) => true,
            _ => false,
        }
    }
    fn render(&self, fb: &mut dyn Framebuffer, _rect: Rectangle, _fonts: &mut Fonts) {
        use crate::geom::{BorderSpec, CornerSpec};
        fb.draw_rounded_rectangle_with_border(
            &self.rect,
            &CornerSpec::Uniform(self.rect.height() as i32 / 22),
            &BorderSpec {
                thickness: 3,
                color: crate::color::BLACK,
            },
            &WHITE,
        );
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
        &self.children
    }
    fn children_mut(&mut self) -> &mut Vec<Box<dyn View>> {
        &mut self.children
    }
    fn id(&self) -> Id {
        self.id
    }
    fn view_id(&self) -> Option<ViewId> {
        Some(self.kind)
    }
}

#[test]
fn clock_input() {
    let r = range(Preference::SetTime).unwrap();
    assert_eq!(r.parse("0000"), Some(0.));
    assert_eq!(r.parse("2359"), Some(1439.));
    assert_eq!(r.display("0930"), "09:30");
    for bad in ["2400", "1260", "900", ""] { assert_eq!(r.parse(bad), None); }
}
