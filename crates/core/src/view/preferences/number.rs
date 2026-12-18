use super::*;

#[derive(Clone, Copy)]
pub(super) struct Range {
    hint: &'static str,
    min: f32,
    max: f32,
    integer: bool,
    scale: f32,
}

pub(super) fn range(p: Preference) -> Option<Range> {
    use Preference::*;
    let (hint, min, max, integer) = match p {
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
        scale: if matches!(p, StripWidth | CornerWidth) {
            50.
        } else {
            1.
        },
    })
}

impl Range {
    fn parse(self, text: &str) -> Option<f32> {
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
        if let (Some(r), Value::Number(n)) = (range(p), p.current(&context.settings)) {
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
                self.apply_value(p, Value::Number(n), hub, rq, context);
            }
            return;
        }
        if key == 10 && r.integer {
            e.text.clear();
        } else if key == 11 {
            e.text.pop();
        } else if key <= 9 || (key == 10 && !r.integer) {
            if e.replace {
                e.text.clear();
            }
            if e.text.len() < 8 {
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
        let value = if e.text.is_empty() {
            "—".into()
        } else {
            e.text.clone()
        };
        let mut buttons = self
            .children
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

    pub(super) fn keypad(&mut self, r: Range, top: i32, bar: i32) {
        let h = bar.min((self.rect.max.y - top) / 6);
        let gap = h / 12;
        let w = (self.rect.width() as i32 - 4 * gap).min(7 * h) / 3;
        let x = self.rect.center().x - 3 * w / 2;
        let input = &self.editor.text;
        let valid = r.parse(input).is_some();
        let bounds = rect![x, top, x + 3 * w, top + h];
        let mut field = Button::new(bounds, Event::Back, r.hint.into())
            .list_row(None)
            .disabled(true);
        field = field.with_value(if input.is_empty() {
            "—".into()
        } else {
            input.clone()
        });
        self.children.push(Box::new(field));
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
            self.children.push(Box::new(b));
        }
    }
}
