use std::ops::{Add, Div, Mul, Sub};

pub(super) fn parse_tile_angle(input: &str) -> Option<f64> {
    let input = input.trim();
    let value = if let Ok(number) = input.parse::<f64>() {
        if number == 999.0 {
            return Some(number);
        }
        number
    } else {
        let mut expression = Expression { rest: input };
        let value = expression.parse(0, 0)?;
        if !expression.rest.trim().is_empty() {
            return None;
        }
        value
    };
    if !value.is_finite() {
        return None;
    }

    let angle = value.rem_euclid(360.0);
    let integer = angle.round();
    Some(if (angle - integer).abs() < 1e-9 {
        integer % 360.0
    } else {
        angle
    })
}

struct Expression<'a> {
    rest: &'a str,
}

impl Expression<'_> {
    fn parse(&mut self, minimum: u8, depth: u8) -> Option<f64> {
        if depth >= 64 {
            return None;
        }
        let mut left = self.operand(depth)?;
        loop {
            self.rest = self.rest.trim_start();
            let Some(operator) = self.rest.chars().next() else {
                break;
            };
            let (precedence, apply): (u8, fn(f64, f64) -> f64) = match operator {
                '+' => (1, f64::add),
                '-' | '−' => (1, f64::sub),
                '*' | '×' => (2, f64::mul),
                '/' | '÷' => (2, f64::div),
                _ => break,
            };
            if precedence < minimum {
                break;
            }
            self.rest = &self.rest[operator.len_utf8()..];
            left = apply(left, self.parse(precedence + 1, depth + 1)?);
            if !left.is_finite() {
                return None;
            }
        }
        Some(left)
    }

    fn operand(&mut self, depth: u8) -> Option<f64> {
        let mut negative = false;
        loop {
            self.rest = self.rest.trim_start();
            if let Some(rest) = self.rest.strip_prefix('+') {
                self.rest = rest;
            } else if let Some(rest) = self.rest.strip_prefix(['-', '−']) {
                self.rest = rest;
                negative = !negative;
            } else {
                break;
            }
        }

        let value = if let Some(rest) = self.rest.strip_prefix('(') {
            self.rest = rest;
            let value = self.parse(0, depth + 1)?;
            self.rest = self.rest.trim_start().strip_prefix(')')?;
            value
        } else {
            self.number()?
        };
        Some(if negative { -value } else { value })
    }

    fn number(&mut self) -> Option<f64> {
        let mut end = self
            .rest
            .bytes()
            .take_while(|c| c.is_ascii_digit() || *c == b'.')
            .count();
        if let Some(exponent) = self.rest[end..].strip_prefix(['e', 'E']) {
            let digits = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
            end = self.rest.len() - digits.len()
                + digits.bytes().take_while(u8::is_ascii_digit).count();
        }
        let (number, rest) = self.rest.split_at(end);
        let value: f64 = number.parse().ok()?;
        self.rest = rest;
        value.is_finite().then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::parse_tile_angle;

    #[test]
    fn evaluates_and_normalizes_angles() {
        for (input, expected) in [
            ("330+180", 150.0),
            ("10 + 20 × 3", 70.0),
            ("(10 + 20) * 3", 90.0),
            ("300 - 180 - 90", 30.0),
            ("90 ÷ 3 / 2", 15.0),
            ("-(60 + 15)", 285.0),
            ("90 + -22.5", 67.5),
            ("3.6e2 + .25", 0.25),
            ("-720", 0.0),
            ("359.99999999999", 0.0),
            ("999", 999.0),
            ("990 + 9", 279.0),
        ] {
            assert_eq!(parse_tile_angle(input), Some(expected), "{input}");
        }
    }

    #[test]
    fn rejects_invalid_and_nonfinite_angles() {
        for input in [
            "",
            "180+",
            "2(30)",
            "(90",
            "90)",
            "1/0",
            "0/0",
            "1e309",
            "1e308 * 2",
        ] {
            assert_eq!(parse_tile_angle(input), None, "{input}");
        }
        let deep = "(".repeat(100) + "30" + &")".repeat(100);
        assert_eq!(parse_tile_angle(&deep), None);
    }
}
