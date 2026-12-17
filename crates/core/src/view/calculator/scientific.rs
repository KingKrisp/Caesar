// The keypad uses conventional precedence. Ivy's separate console evaluates
// expressions right to left and has its own operator syntax.
use std::f64::consts::{E, PI};

type Value = Result<f64, &'static str>;

struct Parser<'a> {
    rest: &'a str,
    degrees: bool,
    ans: f64,
}

pub fn evaluate(text: &str, degrees: bool, ans: f64) -> Value {
    let mut parser = Parser {
        rest: text.trim(),
        degrees,
        ans,
    };
    let result = parser.expression(0, 0)?;
    if !parser.rest.is_empty() {
        return Err("Check expression");
    }
    Ok(result)
}

fn finite(value: f64) -> Value {
    if value.is_nan() {
        Err("Domain error")
    } else if !value.is_finite() {
        Err("Out of range")
    } else {
        Ok(value)
    }
}

impl Parser<'_> {
    fn take(&mut self, token: &str) -> bool {
        if let Some(rest) = self.rest.strip_prefix(token) {
            self.rest = rest.trim_start();
            true
        } else {
            false
        }
    }

    fn atom(&mut self, depth: usize) -> Value {
        if self.take("-") || self.take("−") {
            return Ok(-self.expression(5, depth + 1)?);
        }
        if self.take("+") {
            return self.expression(5, depth + 1);
        }
        if self.take("π") || self.take("pi") {
            return Ok(PI);
        }
        if self.take("Ans") {
            return Ok(self.ans);
        }
        if !self.rest.starts_with("exp") && self.take("e") {
            return Ok(E);
        }
        let len = self
            .rest
            .bytes()
            .take_while(|c| c.is_ascii_digit() || *c == b'.')
            .count();
        if len > 0 {
            let number = self.rest[..len].parse().map_err(|_| "Check number")?;
            self.rest = self.rest[len..].trim_start();
            return finite(number);
        }
        let name = self.rest.split_once('(').ok_or("Missing value")?.0;
        if !name.chars().all(|c| c.is_ascii_alphabetic() || c == '√') {
            return Err("Check expression");
        }
        self.rest = self.rest[name.len() + 1..].trim_start();
        let x = self.expression(0, depth + 1)?;
        if !self.take(")") && !self.rest.is_empty() {
            return Err("Check parentheses");
        }
        let angle = if self.degrees { x.to_radians() } else { x };
        let inverse = |v: f64| if self.degrees { v.to_degrees() } else { v };
        finite(match name {
            "" => x,
            "sqrt" | "√" => x.sqrt(),
            "abs" => x.abs(),
            "ln" => x.ln(),
            "log" => x.log10(),
            "exp" => x.exp(),
            "sin" => angle.sin(),
            "cos" => angle.cos(),
            "tan" if angle.cos().abs() < 1e-14 => return Err("Undefined tangent"),
            "tan" => angle.tan(),
            "asin" => inverse(x.asin()),
            "acos" => inverse(x.acos()),
            "atan" => inverse(x.atan()),
            _ => return Err("Unknown function"),
        })
    }

    fn expression(&mut self, min: u8, depth: usize) -> Value {
        if depth > 64 {
            return Err("Too many nested operations");
        }
        let mut x = self.atom(depth)?;
        loop {
            if self.take("!") {
                if x.fract() != 0. || !(0.0..=170.0).contains(&x) {
                    return Err("Factorial needs an integer from 0 to 170");
                }
                x = (2..=x as u32).fold(1., |a, n| a * n as f64);
                continue;
            }
            if self.take("%") {
                x /= 100.;
                continue;
            }
            if self.take("²") {
                x = finite(x * x)?;
                continue;
            }
            let Some(op) = self.rest.chars().next() else { break };
            let (left, right, implicit) = match op {
                '+' | '-' | '−' => (1, 2, false),
                '*' | '×' | '/' | '÷' => (3, 4, false),
                '^' => (6, 5, false),
                '(' | 'π' | '√' | 'a'..='z' | 'A' => (3, 4, true),
                _ => break,
            };
            if left < min {
                break;
            }
            if !implicit {
                self.rest = self.rest[op.len_utf8()..].trim_start();
            }
            let y = self.expression(right, depth + 1)?;
            x = finite(match op {
                '+' => x + y,
                '-' | '−' => x - y,
                '^' => x.powf(y),
                '/' | '÷' if y == 0. => return Err("Cannot divide by zero"),
                '/' | '÷' => x / y,
                _ => x * y,
            })?;
        }
        Ok(x)
    }
}

pub fn display(value: f64) -> String {
    if value == 0. {
        return "0".into();
    }
    if !(1e-9..1e12).contains(&value.abs()) {
        let text = format!("{value:.11e}");
        let (mantissa, power) = text.split_once('e').unwrap();
        return format!("{}e{}", mantissa.trim_end_matches('0').trim_end_matches('.'), power);
    }
    let digits = (11. - value.abs().log10().floor()).max(0.) as usize;
    let text = format!("{value:.digits$}");
    if digits == 0 {
        text
    } else {
        text.trim_end_matches('0').trim_end_matches('.').into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keypad_expressions() {
        for (text, answer) in [
            ("2×3+4", 10.),
            ("2^3^2", 512.),
            ("-2^2", -4.),
            ("2^-2", 0.25),
            ("(2+3)²", 25.),
            ("3!+√(81)", 15.),
            ("200×15%", 30.),
            ("sin(30)+cos(60)", 1.),
            ("tan(45)", 1.),
            ("asin(1)", 90.),
            ("atan(1)", 45.),
            ("acos(0)", 90.),
            ("ln(e)+log(100)", 3.),
            ("abs(−5)+exp(0)", 6.),
            ("2(3+4)", 14.),
            ("2π", 2. * PI),
            ("Ans÷2", 4.),
            ("√(9", 3.),
            ("0!", 1.),
        ] {
            assert!((evaluate(text, true, 8.).unwrap() - answer).abs() < 1e-10, "{text}");
        }
        assert_eq!(evaluate("sin(π÷2)", false, 0.), Ok(1.));
        assert_eq!(display(0.1 + 0.2), "0.3");
        assert_eq!(display(100000000000.), "100000000000");
    }
    #[test]
    fn rejects_invalid_input() {
        for text in [
            "1÷0", "√(-2)", "1..2", "2+", "tan(90)", "asin(3)", "171!", "0.5!", "2)", "()", "ln(0)",
        ] {
            assert!(evaluate(text, true, 0.).is_err(), "{text}");
        }
        assert!(evaluate(&"(".repeat(1000), true, 0.).is_err());
    }
}
