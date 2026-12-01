//! Pure-Rust Standard & Scientific Calculator for MindSet OS

use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length};

use crate::theme::{
    glass_card, glass_elevated, h_space, primary_button, secondary_button, toggle_button,
    ThemePalette,
};
use crate::Message;

#[derive(Debug, Clone)]
pub struct CalculatorState {
    pub expression: String,
    pub display: String,
    pub scientific_mode: bool,
    pub history: Vec<String>,
    pub error: Option<String>,
}

impl Default for CalculatorState {
    fn default() -> Self {
        Self {
            expression: String::new(),
            display: "0".to_string(),
            scientific_mode: false,
            history: Vec::new(),
            error: None,
        }
    }
}

impl CalculatorState {
    pub fn press_key(&mut self, key: &str) {
        self.error = None;
        match key {
            "AC" => {
                self.expression.clear();
                self.display = "0".to_string();
            }
            "DEL" => {
                self.expression.pop();
                self.display = if self.expression.is_empty() {
                    "0".to_string()
                } else {
                    self.expression.clone()
                };
            }
            "=" => self.evaluate(),
            "pi" => {
                self.expression.push_str("3.14159265359");
                self.display = self.expression.clone();
            }
            "e" => {
                self.expression.push_str("2.71828182846");
                self.display = self.expression.clone();
            }
            "sin" | "cos" | "tan" | "sqrt" | "ln" | "log" => {
                self.expression.push_str(key);
                self.expression.push('(');
                self.display = self.expression.clone();
            }
            "x^2" => {
                self.expression.push_str("^2");
                self.display = self.expression.clone();
            }
            token => {
                self.expression.push_str(token);
                self.display = self.expression.clone();
            }
        }
    }

    pub fn evaluate(&mut self) {
        let expr = self.expression.trim();
        if expr.is_empty() {
            return;
        }
        match eval_math_expr(expr) {
            Ok(val) => {
                let formatted = if (val - val.round()).abs() < 1e-10 && val.abs() < 1e15 {
                    format!("{}", val.round() as i64)
                } else {
                    format!("{:.8}", val)
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_string()
                };
                self.history.insert(0, format!("{expr} = {formatted}"));
                self.history.truncate(6);
                self.display = formatted.clone();
                self.expression = formatted;
                self.error = None;
            }
            Err(e) => {
                self.error = Some(e);
            }
        }
    }
}

pub fn eval_math_expr(input: &str) -> Result<f64, String> {
    let tokens = tokenize(input)?;
    let mut pos = 0usize;
    let val = parse_expr(&tokens, &mut pos)?;
    if pos < tokens.len() {
        return Err("Unexpected trailing token".to_string());
    }
    if val.is_nan() || val.is_infinite() {
        return Err("Math domain error".to_string());
    }
    Ok(val)
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Op(char),
    LParen,
    RParen,
}

fn tokenize(s: &str) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let num_str: String = chars[start..i].iter().collect();
            let val = num_str
                .parse::<f64>()
                .map_err(|_| format!("Invalid number: {num_str}"))?;
            out.push(Tok::Num(val));
            continue;
        }
        if c.is_ascii_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            out.push(Tok::Ident(ident.to_lowercase()));
            continue;
        }
        match c {
            '+' | '-' | '*' | '/' | '^' | '%' => {
                out.push(Tok::Op(c));
                i += 1;
            }
            '(' => {
                out.push(Tok::LParen);
                i += 1;
            }
            ')' => {
                out.push(Tok::RParen);
                i += 1;
            }
            _ => return Err(format!("Unsupported char '{c}'")),
        }
    }
    Ok(out)
}

fn parse_expr(toks: &[Tok], pos: &mut usize) -> Result<f64, String> {
    let mut lhs = parse_term(toks, pos)?;
    while let Some(Tok::Op(op @ ('+' | '-'))) = toks.get(*pos) {
        *pos += 1;
        let rhs = parse_term(toks, pos)?;
        lhs = if *op == '+' { lhs + rhs } else { lhs - rhs };
    }
    Ok(lhs)
}

fn parse_term(toks: &[Tok], pos: &mut usize) -> Result<f64, String> {
    let mut lhs = parse_power(toks, pos)?;
    while let Some(Tok::Op(op @ ('*' | '/' | '%'))) = toks.get(*pos) {
        *pos += 1;
        let rhs = parse_power(toks, pos)?;
        lhs = match op {
            '*' => lhs * rhs,
            '/' => {
                if rhs.abs() < 1e-15 {
                    return Err("Division by zero".to_string());
                }
                lhs / rhs
            }
            '%' => lhs % rhs,
            _ => lhs,
        };
    }
    Ok(lhs)
}

fn parse_power(toks: &[Tok], pos: &mut usize) -> Result<f64, String> {
    let base = parse_unary(toks, pos)?;
    if let Some(Tok::Op('^')) = toks.get(*pos) {
        *pos += 1;
        let exp = parse_power(toks, pos)?;
        return Ok(base.powf(exp));
    }
    Ok(base)
}

fn parse_unary(toks: &[Tok], pos: &mut usize) -> Result<f64, String> {
    if let Some(Tok::Op('-')) = toks.get(*pos) {
        *pos += 1;
        return Ok(-parse_unary(toks, pos)?);
    }
    if let Some(Tok::Op('+')) = toks.get(*pos) {
        *pos += 1;
        return parse_unary(toks, pos);
    }
    parse_primary(toks, pos)
}

fn parse_primary(toks: &[Tok], pos: &mut usize) -> Result<f64, String> {
    match toks.get(*pos).cloned() {
        Some(Tok::Num(v)) => {
            *pos += 1;
            Ok(v)
        }
        Some(Tok::LParen) => {
            *pos += 1;
            let v = parse_expr(toks, pos)?;
            if toks.get(*pos) != Some(&Tok::RParen) {
                return Err("Missing ')'".to_string());
            }
            *pos += 1;
            Ok(v)
        }
        Some(Tok::Ident(name)) => {
            *pos += 1;
            if toks.get(*pos) == Some(&Tok::LParen) {
                *pos += 1;
                let arg = parse_expr(toks, pos)?;
                if toks.get(*pos) != Some(&Tok::RParen) {
                    return Err("Missing ')'".to_string());
                }
                *pos += 1;
                match name.as_str() {
                    "sin" => Ok(arg.to_radians().sin()),
                    "cos" => Ok(arg.to_radians().cos()),
                    "tan" => Ok(arg.to_radians().tan()),
                    "sqrt" => Ok(arg.sqrt()),
                    "ln" => Ok(arg.ln()),
                    "log" => Ok(arg.log10()),
                    _ => Err(format!("Unknown fn {name}")),
                }
            } else {
                match name.as_str() {
                    "pi" => Ok(std::f64::consts::PI),
                    "e" => Ok(std::f64::consts::E),
                    _ => Err(format!("Unknown symbol {name}")),
                }
            }
        }
        _ => Err("Invalid expression".to_string()),
    }
}

pub fn view<'a>(state: &'a CalculatorState, palette: ThemePalette) -> Element<'a, Message> {
    let mode_row = row![
        text("Calculator").size(13).color(palette.text_primary),
        h_space(),
        button(text("Standard").size(11))
            .on_press(Message::CalcSetScientific(false))
            .style(toggle_button(palette, !state.scientific_mode))
            .padding([4, 10]),
        button(text("Scientific").size(11))
            .on_press(Message::CalcSetScientific(true))
            .style(toggle_button(palette, state.scientific_mode))
            .padding([4, 10]),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let display_card = container(
        column![
            text(state.history.first().map(|s| s.as_str()).unwrap_or("Ready"))
                .size(11)
                .color(palette.text_muted),
            row![
                h_space(),
                text(&state.display).size(28).color(palette.text_primary),
            ],
            if let Some(err) = &state.error {
                text(err).size(11).color(palette.danger)
            } else {
                text("").size(10)
            },
        ]
        .spacing(4)
        .padding(12),
    )
    .width(Length::Fill)
    .style(move |_t| glass_elevated(palette));

    let mut keypad = column![].spacing(6);

    if state.scientific_mode {
        let sci_rows = [
            ["sin", "cos", "tan", "sqrt"],
            ["ln", "log", "x^2", "pi"],
            ["(", ")", "^", "e"],
        ];
        for r in sci_rows {
            let mut row_w = row![].spacing(6).width(Length::Fill);
            for k in r {
                row_w = row_w.push(
                    button(
                        text(k)
                            .size(12)
                            .color(palette.text_primary)
                            .align_x(Alignment::Center),
                    )
                    .on_press(Message::CalcPressKey(k.to_string()))
                    .style(secondary_button(palette))
                    .padding([8, 4])
                    .width(Length::FillPortion(1)),
                );
            }
            keypad = keypad.push(row_w);
        }
    }

    let std_rows = [
        ["AC", "DEL", "%", "/"],
        ["7", "8", "9", "*"],
        ["4", "5", "6", "-"],
        ["1", "2", "3", "+"],
        ["0", ".", "(", "="],
    ];

    for r in std_rows {
        let mut row_w = row![].spacing(6).width(Length::Fill);
        for k in r {
            let is_eq = k == "=";
            let base_btn = button(
                text(k)
                    .size(14)
                    .color(if is_eq {
                        palette.accent_text
                    } else {
                        palette.text_primary
                    })
                    .align_x(Alignment::Center),
            )
            .on_press(Message::CalcPressKey(k.to_string()))
            .padding([10, 4])
            .width(Length::FillPortion(1));
            let btn = if is_eq {
                base_btn.style(primary_button(palette))
            } else {
                base_btn.style(secondary_button(palette))
            };
            row_w = row_w.push(btn);
        }
        keypad = keypad.push(row_w);
    }

    container(
        column![mode_row, display_card, keypad]
            .spacing(10)
            .padding(14),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_t| glass_card(palette))
    .into()
}
