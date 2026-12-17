use super::*;
use crate::view::button::Button;

pub struct Keypad {
    id: Id,
    rect: Rectangle,
    children: Vec<Box<dyn View>>,
}

impl Keypad {
    pub fn new(rect: Rectangle, degrees: bool) -> Self {
        let mut pad = Self {
            id: ID_FEEDER.next(),
            rect,
            children: Vec::new(),
        };
        let keys = [
            if degrees { "DEG" } else { "RAD" },
            "sin",
            "cos",
            "tan",
            "ln",
            "log",
            "π",
            "asin",
            "acos",
            "atan",
            "e",
            "exp",
            "√",
            "x²",
            "xʸ",
            "!",
            "(",
            ")",
            "%",
            "7",
            "8",
            "9",
            "DEL",
            "AC",
            "abs",
            "4",
            "5",
            "6",
            "×",
            "÷",
            "Ans",
            "1",
            "2",
            "3",
            "+",
            "−",
            "←",
            "0",
            ".",
            "→",
            "=",
        ];
        let gap = scale_by_dpi(5., CURRENT_DEVICE.dpi) as i32;
        let wide = rect.width() > rect.height() * 2;
        let (columns, rows) = if wide { (9, 5) } else { (6, 7) };
        let x = |i| rect.min.x + rect.width() as i32 * i / columns;
        let y = |i| rect.min.y + rect.height() as i32 * i / rows;
        // Keep the number block together to the right of the scientific keys.
        let landscape = [
            "DEG", "sin", "cos", "tan", "ln", "7", "8", "9", "÷", "π", "asin", "acos", "atan", "log", "4", "5",
            "6", "×", "e", "√", "x²", "xʸ", "exp", "1", "2", "3", "−", "!", "%", "abs", "(", ")", "0", ".", "Ans",
            "+", "←", "", "→", "", "DEL", "AC", "=", "", "",
        ];
        for (index, key) in keys.into_iter().enumerate() {
            let position = if wide {
                landscape
                    .iter()
                    .position(|k| *k == if key == "RAD" { "DEG" } else { key })
                    .unwrap()
            } else {
                index
            } as i32;
            let (row, col) = (position / columns, position % columns);
            let span = match key {
                "=" if wide => 3,
                "=" => 2,
                "←" | "→" if wide => 2,
                _ => 1,
            };
            let r = rect![x(col) + gap, y(row) + gap, x(col + span) - gap, y(row + 1) - gap];
            let button = Button::new(r, Event::CalculatorKey(key), key.into()).calculator_key();
            pad.children.push(Box::new(button));
        }
        pad
    }
}

impl View for Keypad {
    fn handle_event(&mut self, evt: &Event, _: &Hub, _: &mut Bus, _: &mut RenderQueue, _: &mut Context) -> bool {
        matches!(evt,Event::Gesture(GestureEvent::Tap(p)) if self.rect.includes(*p))
    }
    fn render(&self, fb: &mut dyn Framebuffer, _: Rectangle, _: &mut Fonts) {
        fb.draw_rectangle(&self.rect, crate::color::WHITE);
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
}
