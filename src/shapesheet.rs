// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! ShapeSheet: formula-driven shapes. Any shape can have formulas for its width, height, position, angle,
//! text, font size, line weight, colors, or any of its data fields; a formula is worked out again whenever
//! anything it uses changes. Right-click a shape > ShapeSheet...
//!
//! Formulas are plain expressions worked out by a small evaluator built into the app (nothing is run or loaded
//! from outside): numbers, text in quotes, `+ - * / ^ &` (join text), comparisons, brackets and these:
//! `IF AND OR NOT MIN MAX ABS SQRT ROUND INT LEN UPPER LOWER VALUE RGB COUNT SUM AVG REF`.
//! A cell of the shape itself is written by name (`Width`, `Height`, `X`, `Y`, `Angle`, `Text`, `FontSize`,
//! `LineWeight`, `Fill`, `Line`); one of its data fields is `[Field name]`. `REF("Core switch", "Width")` reads
//! another shape on the page, `COUNT("Status", "Down")` counts the shapes whose Status is Down, `SUM("Ports")`
//! adds a data field up over the page. Example: Fill  =IF([Status]="Down", "#D93B3B", "#3BA55C").

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Align2, Color32, RichText};

/// Cells every shape has (the names formulas use), in the order the window lists them.
pub const CELLS: [&str; 10] = ["Width", "Height", "X", "Y", "Angle", "Text", "FontSize", "LineWeight", "Fill", "Line"];
/// Longest formula kept.
pub const MAX_FORMULA_CHARS: usize = 500;
/// Most formulas one shape keeps.
pub const MAX_FORMULAS: usize = 40;
/// The longest text a formula may build or store (a formula such as =Text&Text would otherwise double the label every frame).
pub const MAX_TEXT_BYTES: usize = 10_000;
/// Most work one recalculation of a page may do (one unit per formula worked out, per shape a page-wide function
/// scans, and per shape copied for a pass); past it the rest waits for the next frame, so a drawing with thousands of
/// formulas can't freeze the window.
pub const MAX_RECALC_WORK: u64 = 4_000_000;

thread_local! {
    static WORK: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn spend(units: usize) {
    WORK.with(|w| w.set(w.get().saturating_add(units as u64)));
}

fn spent() -> u64 {
    WORK.with(|w| w.get())
}

/// How deep expressions may nest (a longer chain of brackets is refused).
const MAX_DEPTH: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Num(f64),
    Text(String),
}

impl Val {
    fn num(&self) -> Result<f64, String> {
        match self {
            Val::Num(n) if n.is_finite() => Ok(*n),
            Val::Num(_) => Err("a number became too big to use".to_string()),
            Val::Text(t) => crate::datavisuals::number(t).map(f64::from).ok_or_else(|| if t.is_empty() { "a value is empty".to_string() } else { format!("\"{t}\" is not a number") }),
        }
    }

    fn text(&self) -> String {
        match self {
            Val::Num(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", *n as i64),
            Val::Num(n) => format!("{n:.4}").trim_end_matches('0').trim_end_matches('.').to_string(),
            Val::Text(t) => t.clone(),
        }
    }

    pub fn show(&self) -> String {
        self.text()
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    Field(String),
    Op(&'static str),
    Open,
    Close,
    Comma,
}

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            ' ' | '\t' | '\n' => i += 1,
            '0'..='9' | '.' if c[i] != '.' || c.get(i + 1).is_some_and(|d| d.is_ascii_digit()) => {
                let s = i;
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                    i += 1;
                }
                out.push(Tok::Num(c[s..i].iter().collect::<String>().parse().map_err(|_| "a number is written wrongly".to_string())?));
            }
            '"' => {
                let mut t = String::new();
                i += 1;
                loop {
                    match c.get(i) {
                        None => return Err("a quote is not closed".into()),
                        Some('"') if c.get(i + 1) == Some(&'"') => {
                            t.push('"');
                            i += 2;
                        }
                        Some('"') => {
                            i += 1;
                            break;
                        }
                        Some(ch) => {
                            t.push(*ch);
                            i += 1;
                        }
                    }
                }
                out.push(Tok::Str(t));
            }
            '[' => {
                let s = i + 1;
                while i < c.len() && c[i] != ']' {
                    i += 1;
                }
                if i >= c.len() {
                    return Err("a [ is not closed".into());
                }
                out.push(Tok::Field(c[s..i].iter().collect::<String>().trim().to_string()));
                i += 1;
            }
            ch if ch.is_alphabetic() || ch == '_' => {
                let s = i;
                while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_' || c[i] == '.') {
                    i += 1;
                }
                out.push(Tok::Ident(c[s..i].iter().collect()));
            }
            '(' => {
                out.push(Tok::Open);
                i += 1;
            }
            ')' => {
                out.push(Tok::Close);
                i += 1;
            }
            ',' | ';' => {
                out.push(Tok::Comma);
                i += 1;
            }
            '<' | '>' | '=' => {
                let two: String = c[i..(i + 2).min(c.len())].iter().collect();
                let op = match two.as_str() {
                    "<=" => "<=",
                    ">=" => ">=",
                    "<>" => "<>",
                    _ => match c[i] {
                        '<' => "<",
                        '>' => ">",
                        _ => "=",
                    },
                };
                out.push(Tok::Op(op));
                i += op.len();
            }
            '+' | '-' | '*' | '/' | '^' | '&' => {
                out.push(Tok::Op(match c[i] {
                    '+' => "+",
                    '-' => "-",
                    '*' => "*",
                    '/' => "/",
                    '^' => "^",
                    _ => "&",
                }));
                i += 1;
            }
            other => return Err(format!("\"{other}\" isn't allowed in a formula")),
        }
    }
    Ok(out)
}

/// What a formula can read: the page (other shapes) and the shape it belongs to.
pub struct Ctx<'a> {
    pub page: &'a Page,
    pub me: &'a Shape,
}

struct Parser<'a> {
    t: Vec<Tok>,
    at: usize,
    ctx: &'a Ctx<'a>,
    depth: usize,
}

fn hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// A color from "#RRGGBB" or a plain name.
pub fn parse_color(t: &str) -> Option<Color32> {
    let t = t.trim();
    if let Some(h) = t.strip_prefix('#') {
        if h.len() == 6 {
            let v = u32::from_str_radix(h, 16).ok()?;
            return Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8));
        }
        return None;
    }
    Some(match t.to_ascii_lowercase().as_str() {
        "red" => Color32::from_rgb(0xD9, 0x3B, 0x3B),
        "green" => Color32::from_rgb(0x3B, 0xA5, 0x5C),
        "blue" => Color32::from_rgb(0x2B, 0x7C, 0xE0),
        "orange" | "amber" => Color32::from_rgb(0xF0, 0xA5, 0x00),
        "yellow" => Color32::from_rgb(0xF5, 0xD5, 0x3A),
        "purple" => Color32::from_rgb(0x7B, 0x3F, 0xC4),
        "grey" | "gray" => Color32::from_gray(128),
        "white" => Color32::WHITE,
        "black" => Color32::BLACK,
        _ => return None,
    })
}

/// The value of a cell of a shape: a standard cell, or `Data.<label>`.
pub fn cell_value(s: &Shape, name: &str) -> Option<Val> {
    let n = name.trim().to_ascii_lowercase();
    if let Some(label) = n.strip_prefix("data.") {
        let d = s.data.iter().find(|d| d.label.to_ascii_lowercase() == label)?;
        return Some(match crate::datavisuals::number(&d.value) {
            Some(v) => Val::Num(v as f64),
            None => Val::Text(d.value.clone()),
        });
    }
    Some(match n.as_str() {
        "width" => Val::Num(s.size.x as f64),
        "height" => Val::Num(s.size.y as f64),
        "x" | "pinx" => Val::Num(s.center.x as f64),
        "y" | "piny" => Val::Num(s.center.y as f64),
        "angle" => Val::Num(s.angle as f64),
        "text" => Val::Text(s.text.clone()),
        "fontsize" => Val::Num(s.style.font_size as f64),
        "lineweight" => Val::Num(s.style.line_width as f64),
        "fill" => Val::Text(hex(s.style.fill)),
        "line" => Val::Text(hex(s.style.line)),
        _ => return None,
    })
}

fn data_value(s: &Shape, label: &str) -> Val {
    match s.data.iter().find(|d| d.label.eq_ignore_ascii_case(label)) {
        Some(d) => match crate::datavisuals::number(&d.value) {
            Some(v) => Val::Num(v as f64),
            None => Val::Text(d.value.clone()),
        },
        None => Val::Text(String::new()),
    }
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.at)
    }

    fn eat_op(&mut self, ops: &[&str]) -> Option<&'static str> {
        if let Some(Tok::Op(o)) = self.peek()
            && ops.contains(o) {
                let o = *o;
                self.at += 1;
                return Some(o);
            }
        None
    }

    fn compare(&mut self) -> Result<Val, String> {
        let mut l = self.concat()?;
        while let Some(op) = self.eat_op(&["=", "<>", "<", ">", "<=", ">="]) {
            let r = self.concat()?;
            let ord = match (&l, &r) {
                (Val::Num(a), Val::Num(b)) => a.partial_cmp(b),
                _ => match (l.num(), r.num()) {
                    (Ok(a), Ok(b)) if matches!((&l, &r), (Val::Num(_), _) | (_, Val::Num(_))) => a.partial_cmp(&b),
                    _ => Some(l.text().to_lowercase().cmp(&r.text().to_lowercase())),
                },
            };
            let ord = ord.ok_or("can't compare these")?;
            let yes = match op {
                "=" => ord.is_eq(),
                "<>" => ord.is_ne(),
                "<" => ord.is_lt(),
                ">" => ord.is_gt(),
                "<=" => ord.is_le(),
                _ => ord.is_ge(),
            };
            l = Val::Num(f64::from(u8::from(yes)));
        }
        Ok(l)
    }

    fn concat(&mut self) -> Result<Val, String> {
        let mut l = self.sum()?;
        while self.eat_op(&["&"]).is_some() {
            let r = self.sum()?;
            let (a, b) = (l.text(), r.text());
            if a.len() + b.len() > MAX_TEXT_BYTES {
                return Err("would make text longer than 10,000 characters".into());
            }
            l = Val::Text(a + &b);
        }
        Ok(l)
    }

    fn sum(&mut self) -> Result<Val, String> {
        let mut l = self.product()?;
        while let Some(op) = self.eat_op(&["+", "-"]) {
            let r = self.product()?;
            let (a, b) = (l.num()?, r.num()?);
            l = Val::Num(if op == "+" { a + b } else { a - b });
        }
        Ok(l)
    }

    fn product(&mut self) -> Result<Val, String> {
        let mut l = self.power()?;
        while let Some(op) = self.eat_op(&["*", "/"]) {
            let r = self.power()?;
            let (a, b) = (l.num()?, r.num()?);
            if op == "/" && b == 0.0 {
                return Err("divides by zero".into());
            }
            l = Val::Num(if op == "*" { a * b } else { a / b });
        }
        Ok(l)
    }

    fn power(&mut self) -> Result<Val, String> {
        let l = self.unary()?;
        if self.eat_op(&["^"]).is_some() {
            let r = self.power()?;
            let v = l.num()?.powf(r.num()?);
            return if v.is_finite() { Ok(Val::Num(v)) } else { Err("the power is too big".into()) };
        }
        Ok(l)
    }

    fn unary(&mut self) -> Result<Val, String> {
        if self.eat_op(&["-"]).is_some() {
            return Ok(Val::Num(-self.unary()?.num()?));
        }
        if self.eat_op(&["+"]).is_some() {
            return self.unary();
        }
        self.atom()
    }

    fn atom(&mut self) -> Result<Val, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("is nested too deeply".into());
        }
        let tok = self.t.get(self.at).cloned().ok_or("ends too soon")?;
        self.at += 1;
        let v = match tok {
            Tok::Num(n) => Val::Num(n),
            Tok::Str(s) => Val::Text(s),
            Tok::Field(f) => data_value(self.ctx.me, &f),
            Tok::Open => {
                let v = self.compare()?;
                match self.t.get(self.at) {
                    Some(Tok::Close) => self.at += 1,
                    _ => return Err("a ( is not closed".into()),
                }
                v
            }
            Tok::Ident(name) => {
                if matches!(self.peek(), Some(Tok::Open)) {
                    self.at += 1;
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Tok::Close)) {
                        loop {
                            args.push(self.compare()?);
                            match self.t.get(self.at) {
                                Some(Tok::Comma) => self.at += 1,
                                Some(Tok::Close) => break,
                                _ => return Err(format!("{name}( is not closed")),
                            }
                        }
                    }
                    self.at += 1;
                    self.call(&name, args)?
                } else {
                    match name.to_ascii_lowercase().as_str() {
                        "true" => Val::Num(1.0),
                        "false" => Val::Num(0.0),
                        "pi" => Val::Num(std::f64::consts::PI),
                        _ => cell_value(self.ctx.me, &name).ok_or_else(|| format!("doesn't know \"{name}\" (use a cell name such as Width, or [a data field])"))?,
                    }
                }
            }
            other => return Err(format!("didn't expect {other:?}")),
        };
        self.depth -= 1;
        Ok(v)
    }

    fn call(&self, name: &str, a: Vec<Val>) -> Result<Val, String> {
        let want = |n: usize| if a.len() == n { Ok(()) } else { Err(format!("{name} needs {n} value{}", if n == 1 { "" } else { "s" })) };
        let nums = || a.iter().map(Val::num).collect::<Result<Vec<f64>, String>>();
        let fin = |v: f64| if v.is_finite() { Ok(Val::Num(v)) } else { Err(format!("{name} gave no number")) };
        match name.to_ascii_uppercase().as_str() {
            "IF" => {
                if a.len() < 2 || a.len() > 3 {
                    return Err("IF needs a test, a value if true and (optionally) a value if not".into());
                }
                let yes = match &a[0] {
                    Val::Num(n) => *n != 0.0,
                    Val::Text(t) => !t.is_empty(),
                };
                Ok(if yes { a[1].clone() } else { a.get(2).cloned().unwrap_or(Val::Text(String::new())) })
            }
            "AND" => Ok(Val::Num(f64::from(u8::from(nums()?.iter().all(|n| *n != 0.0))))),
            "OR" => Ok(Val::Num(f64::from(u8::from(nums()?.iter().any(|n| *n != 0.0))))),
            "NOT" => {
                want(1)?;
                Ok(Val::Num(f64::from(u8::from(a[0].num()? == 0.0))))
            }
            "MIN" | "MAX" => {
                let v = nums()?;
                if v.is_empty() {
                    return Err(format!("{name} needs at least one value"));
                }
                fin(if name.eq_ignore_ascii_case("MIN") { v.iter().cloned().fold(f64::MAX, f64::min) } else { v.iter().cloned().fold(f64::MIN, f64::max) })
            }
            "ABS" => {
                want(1)?;
                fin(a[0].num()?.abs())
            }
            "SQRT" => {
                want(1)?;
                let v = a[0].num()?;
                if v < 0.0 { Err("SQRT of a negative number".into()) } else { fin(v.sqrt()) }
            }
            "INT" => {
                want(1)?;
                fin(a[0].num()?.floor())
            }
            "ROUND" => {
                if a.is_empty() || a.len() > 2 {
                    return Err("ROUND needs a number and (optionally) the decimals".into());
                }
                let d = a.get(1).map(Val::num).transpose()?.unwrap_or(0.0).clamp(0.0, 8.0);
                let k = 10f64.powf(d.round());
                fin((a[0].num()? * k).round() / k)
            }
            "LEN" => {
                want(1)?;
                Ok(Val::Num(a[0].text().chars().count() as f64))
            }
            "UPPER" => {
                want(1)?;
                Ok(Val::Text(a[0].text().to_uppercase()))
            }
            "LOWER" => {
                want(1)?;
                Ok(Val::Text(a[0].text().to_lowercase()))
            }
            "VALUE" => {
                want(1)?;
                Ok(Val::Num(a[0].num()?))
            }
            "RGB" => {
                want(3)?;
                let v = nums()?;
                Ok(Val::Text(format!("#{:02X}{:02X}{:02X}", v[0].clamp(0.0, 255.0) as u8, v[1].clamp(0.0, 255.0) as u8, v[2].clamp(0.0, 255.0) as u8)))
            }
            "COUNT" => {
                want(2)?;
                spend(self.ctx.page.shapes.len());
                let (field, value) = (a[0].text(), a[1].text());
                let n = self.ctx.page.shapes.iter().filter(|s| s.data.iter().any(|d| d.label.eq_ignore_ascii_case(&field) && d.value.trim().eq_ignore_ascii_case(value.trim()))).count();
                Ok(Val::Num(n as f64))
            }
            "SUM" | "AVG" => {
                want(1)?;
                spend(self.ctx.page.shapes.len());
                let field = a[0].text();
                let v: Vec<f32> = self.ctx.page.shapes.iter().filter_map(|s| s.data.iter().find(|d| d.label.eq_ignore_ascii_case(&field)).and_then(|d| crate::datavisuals::number(&d.value))).collect();
                if name.eq_ignore_ascii_case("SUM") {
                    fin(v.iter().map(|x| *x as f64).sum())
                } else if v.is_empty() {
                    Err(format!("no shape has a number in \"{field}\""))
                } else {
                    fin(v.iter().map(|x| *x as f64).sum::<f64>() / v.len() as f64)
                }
            }
            "REF" => {
                want(2)?;
                spend(self.ctx.page.shapes.len());
                let (who, cell) = (a[0].text(), a[1].text());
                let s = self.ctx.page.shapes.iter().find(|s| name_of(s).eq_ignore_ascii_case(who.trim())).ok_or_else(|| format!("no shape is called \"{who}\""))?;
                cell_value(s, &cell).ok_or_else(|| format!("\"{who}\" has no \"{cell}\""))
            }
            other => Err(format!("doesn't know the function {other}")),
        }
    }
}

/// Work out one formula (with or without a leading "=") for a shape on a page.
pub fn eval(formula: &str, page: &Page, me: &Shape) -> Result<Val, String> {
    let f = formula.trim().trim_start_matches('=');
    if f.chars().count() > MAX_FORMULA_CHARS {
        return Err(format!("is longer than {MAX_FORMULA_CHARS} characters"));
    }
    spend(1);
    let ctx = Ctx { page, me };
    let mut p = Parser { t: lex(f)?, at: 0, ctx: &ctx, depth: 0 };
    if p.t.is_empty() {
        return Err("is empty".into());
    }
    let v = p.compare()?;
    if p.at < p.t.len() {
        return Err("has something left over at the end".into());
    }
    // An answer that overflowed to infinity (or is not a number) is refused: it would otherwise end up in a size or position.
    if matches!(&v, Val::Num(n) if !n.is_finite()) {
        return Err("a number became too big to use".into());
    }
    // Whatever the formula did on the way, its answer may not be longer than MAX_TEXT_BYTES.
    if matches!(&v, Val::Text(t) if t.len() > MAX_TEXT_BYTES) {
        return Err("would make text longer than 10,000 characters".into());
    }
    Ok(v)
}

/// Put a worked-out value into a cell of the shape.
pub fn apply_value(s: &mut Shape, cell: &str, v: &Val) -> Result<(), String> {
    let n = cell.trim().to_ascii_lowercase();
    if let Some(label) = n.strip_prefix("data.") {
        let text = v.text();
        if text.len() > MAX_TEXT_BYTES {
            return Err("would make text longer than 10,000 characters".into());
        }
        let real = s.data.iter().find(|d| d.label.to_ascii_lowercase() == label).map(|d| d.label.clone()).unwrap_or_else(|| cell.trim()["data.".len()..].to_string());
        match s.data.iter_mut().find(|d| d.label == real) {
            Some(d) => d.value = text,
            None => s.data.push(DataField { label: real, value: text }),
        }
        return Ok(());
    }
    match n.as_str() {
        "width" => s.size.x = (v.num()? as f32).clamp(4.0, 5000.0),
        "height" => s.size.y = (v.num()? as f32).clamp(4.0, 5000.0),
        "x" | "pinx" => s.center.x = (v.num()? as f32).clamp(-100_000.0, 100_000.0),
        "y" | "piny" => s.center.y = (v.num()? as f32).clamp(-100_000.0, 100_000.0),
        "angle" => s.angle = (v.num()? as f32).rem_euclid(360.0),
        "text" => {
            let t = v.text();
            if t.len() > MAX_TEXT_BYTES {
                return Err("would make text longer than 10,000 characters".into());
            }
            s.text = t;
        }
        "fontsize" => s.style.font_size = (v.num()? as f32).clamp(4.0, 200.0),
        "lineweight" => s.style.line_width = (v.num()? as f32).clamp(0.0, 50.0),
        "fill" => {
            s.style.fill = parse_color(&v.text()).ok_or_else(|| format!("\"{}\" is not a color (use #RRGGBB or a name like red)", v.text()))?;
            s.style.no_fill = false;
        }
        "line" => {
            s.style.line = parse_color(&v.text()).ok_or_else(|| format!("\"{}\" is not a color (use #RRGGBB or a name like red)", v.text()))?;
            s.style.no_line = false;
        }
        _ => return Err(format!("there is no cell \"{cell}\"")),
    }
    Ok(())
}

fn same_value(a: &Shape, b: &Shape) -> bool {
    a.size == b.size && a.center == b.center && a.angle == b.angle && a.text == b.text && a.style.font_size == b.style.font_size && a.style.line_width == b.style.line_width && a.style.fill == b.style.fill && a.style.line == b.style.line && a.data == b.data
}

/// Work every formula on the page out (a few passes, so shapes that read each other settle). True if anything changed.
/// A formula with an error leaves its cell as it was.
pub fn recalc(page: &mut Page) -> bool {
    if page.shapes.iter().all(|s| s.formulas.is_empty()) {
        return false;
    }
    let mut changed_any = false;
    WORK.with(|w| w.set(0));
    'passes: for _ in 0..4 {
        spend(page.shapes.len());
        let snapshot = page.clone();
        let mut changed = false;
        for i in 0..page.shapes.len() {
            if page.shapes[i].formulas.is_empty() {
                continue;
            }
            if spent() > MAX_RECALC_WORK {
                changed_any |= changed;
                break 'passes;
            }
            let mut cur = page.shapes[i].clone();
            for (cell, formula) in page.shapes[i].formulas.clone() {
                if let Ok(v) = eval(&formula, &snapshot, &cur) {
                    let _ = apply_value(&mut cur, &cell, &v);
                }
            }
            if !same_value(&cur, &page.shapes[i]) {
                if cur.text != page.shapes[i].text {
                    // The label was rewritten, so its formatting no longer lines up.
                    cur.rich.clear();
                }
                page.shapes[i] = cur;
                changed = true;
            }
        }
        changed_any |= changed;
        if !changed {
            break;
        }
    }
    changed_any
}

/// The window opened by right-click > ShapeSheet.
#[derive(Default)]
pub struct SheetState {
    pub id: Option<u64>,
}

impl App {
    /// Work every page's formulas out (cheap when nothing has any).
    pub fn recalc_formulas(&mut self) {
        self.autosize_shapes();
        let mut any = false;
        for p in &mut self.doc.pages {
            any |= recalc(p);
        }
        if any {
            self.mark_changed();
        }
    }

    pub fn sheet_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.sheet.id else { return };
        let Some(shape) = self.cur().shape(id).cloned() else {
            self.sheet.id = None;
            return;
        };
        let mut open = true;
        let mut edited: Option<(String, String)> = None;
        let page = self.cur().clone();
        crate::app::window(format!("ShapeSheet \u{2014} {}", name_of(&shape))).open(&mut open).resizable(true).default_width(560.0).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Type a formula beginning with = in any row (empty it to take it away). Formulas are worked out again whenever anything they use changes. Functions: IF AND OR NOT MIN MAX ABS SQRT ROUND INT LEN UPPER LOWER VALUE RGB COUNT SUM AVG REF. A data field is written [Field name].")).size(11.0).color(Color32::from_gray(110)));
            ui.add_space(4.0);
            let mut rows: Vec<String> = CELLS.iter().map(|c| c.to_string()).collect();
            for d in &shape.data {
                rows.push(format!("Data.{}", d.label));
            }
            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                egui::Grid::new("sheetgrid").num_columns(3).spacing([8.0, 4.0]).striped(true).show(ui, |ui| {
                    ui.label(RichText::new(&*crate::locale::t("Cell")).strong());
                    ui.label(RichText::new(&*crate::locale::t("Value")).strong());
                    ui.label(RichText::new(&*crate::locale::t("Formula")).strong());
                    ui.end_row();
                    for cell in &rows {
                        ui.label(cell);
                        let cur = cell_value(&shape, cell).map(|v| v.show()).unwrap_or_default();
                        let mut f = shape.formulas.get(cell).cloned().unwrap_or_default();
                        let before = f.clone();
                        ui.vertical(|ui| {
                            ui.label(RichText::new(cur).monospace());
                            if !f.trim().is_empty()
                                && let Err(e) = eval(&f, &page, &shape) {
                                    ui.label(RichText::new(format!("Formula {e}")).size(10.0).color(Color32::from_rgb(0xC6, 0x28, 0x28)));
                                }
                        });
                        ui.add(egui::TextEdit::singleline(&mut f).desired_width(340.0).hint_text(&*crate::locale::t("=")).font(egui::TextStyle::Monospace));
                        if f != before {
                            edited = Some((cell.clone(), f));
                        }
                        ui.end_row();
                    }
                });
            });
        });
        if let Some((cell, f)) = edited {
            self.checkpoint_unless_typing();
            if let Some(s) = self.cur_mut().shape_mut(id) {
                if f.trim().is_empty() {
                    s.formulas.remove(&cell);
                } else if s.formulas.len() < MAX_FORMULAS || s.formulas.contains_key(&cell) {
                    s.formulas.insert(cell, f.chars().take(MAX_FORMULA_CHARS).collect());
                }
            }
            self.recalc_formulas();
        }
        if !open {
            self.sheet.id = None;
        }
    }

    /// One undo step for a run of typing in the ShapeSheet (a new step only when the last edit was elsewhere).
    fn checkpoint_unless_typing(&mut self) {
        let key = self.sheet.id;
        if self.sheet_undo_for != key || self.sheet_undo_at.elapsed().as_secs_f32() > 3.0 {
            self.checkpoint();
            self.sheet_undo_for = key;
        }
        self.sheet_undo_at = std::time::Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn dev(id: u64, name: &str, data: &[(&str, &str)]) -> Shape {
        let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(100.0 * id as f32, 100.0));
        s.text = name.into();
        s.size = eframe::egui::vec2(120.0, 60.0);
        s.data = data.iter().map(|(l, v)| DataField { label: l.to_string(), value: v.to_string() }).collect();
        s
    }

    fn calc(f: &str, page: &Page, me: &Shape) -> String {
        match eval(f, page, me) {
            Ok(v) => v.show(),
            Err(e) => format!("ERR {e}"),
        }
    }

    #[test]
    fn arithmetic_text_comparisons_and_functions() {
        let me = dev(1, "core", &[("Used", "30"), ("Total", "48"), ("Status", "Down")]);
        let page = Page::new("P".into());
        assert_eq!(calc("=2+3*4", &page, &me), "14");
        assert_eq!(calc("=(2+3)*4", &page, &me), "20");
        assert_eq!(calc("=2^3^2", &page, &me), "512", "right to left");
        assert_eq!(calc("=-Width/2", &page, &me), "-60");
        assert_eq!(calc("=ROUND([Used]/[Total]*100)", &page, &me), "63");
        assert_eq!(calc("=ROUND(10/3, 2)", &page, &me), "3.33");
        assert_eq!(calc("=\"Port \" & [Used] & \"/\" & [Total]", &page, &me), "Port 30/48");
        assert_eq!(calc("=IF([Status]=\"down\", \"#FF0000\", \"#00FF00\")", &page, &me), "#FF0000", "text compares without case");
        assert_eq!(calc("=IF(Width>100, 1, 0)", &page, &me), "1");
        assert_eq!(calc("=MAX(1,5,3)+MIN(4,2)", &page, &me), "7");
        assert_eq!(calc("=UPPER(Text) & LEN(Text)", &page, &me), "CORE4");
        assert_eq!(calc("=AND(1,Width>0)", &page, &me), "1");
        assert_eq!(calc("=RGB(255,0,16)", &page, &me), "#FF0010");
        assert_eq!(calc("=SQRT(16)+ABS(-1)+INT(2.9)", &page, &me), "7");
    }

    #[test]
    fn mistakes_are_reported_in_plain_words_and_never_crash() {
        let me = dev(1, "core", &[("Note", "hello")]);
        let page = Page::new("P".into());
        for (f, needle) in [
            ("=1/0", "zero"),
            ("=Nonsense", "doesn't know"),
            ("=1+", "ends too soon"),
            ("=(1+2", "not closed"),
            ("=\"abc", "quote"),
            ("=[Note]+1", "not a number"),
            ("=FOO(1)", "function"),
            ("=SQRT(-1)", "negative"),
            ("=1 2", "left over"),
            ("=@", "isn't allowed"),
            ("=", "empty"),
            ("=REF(\"nobody\",\"Width\")", "no shape"),
            ("=2^99999", "too big"),
        ] {
            let r = eval(f, &page, &me);
            assert!(r.as_ref().err().is_some_and(|e| e.contains(needle)), "{f}: {r:?}");
        }
        let deep = format!("={}1{}", "(".repeat(200), ")".repeat(200));
        assert!(eval(&deep, &page, &me).is_err(), "deep nesting is refused, not a stack overflow");
        assert!(eval(&format!("={}", "1+".repeat(400) + "1"), &page, &me).is_err(), "over-long formulas are refused");
    }

    #[test]
    fn formulas_drive_the_shape_and_follow_the_data_and_other_shapes() {
        let mut p = Page::new("P".into());
        let mut a = dev(1, "core", &[("Status", "Up"), ("Used", "30"), ("Total", "60")]);
        a.formulas.insert("Fill".into(), "=IF([Status]=\"Down\", \"red\", \"green\")".into());
        a.formulas.insert("Text".into(), "=\"core \" & ROUND([Used]/[Total]*100) & \"%\"".into());
        a.formulas.insert("Data.Free".into(), "=[Total]-[Used]".into());
        let mut b = dev(2, "edge", &[("Used", "5")]);
        b.formulas.insert("Width".into(), "=REF(\"core\",\"Width\")/2".into());
        b.formulas.insert("Height".into(), "=Width/2".into());
        let mut c = dev(3, "tally", &[]);
        c.formulas.insert("Text".into(), "=\"Total used: \" & SUM(\"Used\") & \", up: \" & COUNT(\"Status\",\"up\")".into());
        p.shapes = vec![a, b, c];
        assert!(recalc(&mut p));
        let s = |i: usize| &p.shapes[i];
        assert_eq!(s(0).style.fill, parse_color("green").unwrap());
        assert_eq!(s(0).text, "core 50%");
        assert_eq!(s(0).data.iter().find(|d| d.label == "Free").map(|d| d.value.as_str()), Some("30"));
        assert_eq!((s(1).size.x, s(1).size.y), (60.0, 30.0), "Height reads the Width worked out just before");
        assert_eq!(s(2).text, "Total used: 35, up: 1");
        // Change the data and everything follows.
        p.shapes[0].data.iter_mut().find(|d| d.label == "Status").unwrap().value = "Down".into();
        p.shapes[0].data.iter_mut().find(|d| d.label == "Used").unwrap().value = "60".into();
        assert!(recalc(&mut p));
        assert_eq!(p.shapes[0].style.fill, parse_color("red").unwrap());
        assert_eq!(p.shapes[0].text, "core 100%");
        assert_eq!(p.shapes[2].text, "Total used: 65, up: 0");
        assert!(!recalc(&mut p), "nothing left to change");
        // A formula with a mistake leaves its cell alone.
        p.shapes[1].formulas.insert("Angle".into(), "=1/0".into());
        recalc(&mut p);
        assert_eq!(p.shapes[1].angle, 0.0);
        // Two shapes that read each other settle without looping forever.
        p.shapes[0].formulas.insert("Width".into(), "=REF(\"edge\",\"Width\")+10".into());
        p.shapes[1].formulas.insert("Width".into(), "=REF(\"core\",\"Width\")+10".into());
        let _ = recalc(&mut p);
    }

    #[test]
    fn formulas_survive_saving_and_the_window_edits_them() {
        let mut doc = Document::blank();
        let mut s = dev(1, "core", &[("Status", "Down")]);
        s.formulas.insert("Fill".into(), "=IF([Status]=\"Down\",\"red\",\"green\")".into());
        doc.pages[0].shapes.push(s);
        let back: Document = serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(back.pages[0].shapes[0].formulas, doc.pages[0].shapes[0].formulas);
        let path = std::env::temp_dir().join("ds_formulas.vsdx");
        crate::vsdx_write::write(&doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let again = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(again.pages[0].shapes[0].formulas, doc.pages[0].shapes[0].formulas);

        // Through the app: recalc runs on its own and marks the drawing changed.
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = doc;
        h.app.page = 0;
        h.app.dirty = false;
        h.frame();
        assert_eq!(h.app.cur().shapes[0].style.fill, parse_color("red").unwrap());
        assert!(h.app.dirty);
        h.app.sheet.id = Some(1);
        h.frame();
        h.frame();
        assert_eq!(h.app.sheet.id, Some(1), "the window stays open");
    }

    #[test]
    fn a_formula_that_feeds_on_itself_cannot_grow_text_without_end() {
        let mut p = Page::new("P".into());
        let mut a = dev(1, "x", &[("Note", "y")]);
        a.formulas.insert("Text".into(), "=Text&Text".into());
        a.formulas.insert("Data.Note".into(), "=[Note]&[Note]".into());
        p.shapes.push(a);
        for _ in 0..200 {
            recalc(&mut p);
        }
        assert!(p.shapes[0].text.len() <= MAX_TEXT_BYTES, "{}", p.shapes[0].text.len());
        assert!(p.shapes[0].data[0].value.len() <= MAX_TEXT_BYTES);
        assert!(eval("=\"a\"&\"b\"", &p, &p.shapes[0]).is_ok());
        let long = "x".repeat(MAX_TEXT_BYTES);
        let mut s = dev(2, &long, &[]);
        s.formulas.insert("Text".into(), "=Text&\"more\"".into());
        assert!(eval("=Text&\"more\"", &p, &s).is_err());
    }

    #[test]
    fn a_page_of_expensive_formulas_stops_at_its_work_budget_instead_of_freezing() {
        let mut p = Page::new("P".into());
        for id in 1..=3000u64 {
            let mut s = dev(id, "n", &[("Status", "Up")]);
            for k in 0..40 {
                s.formulas.insert(format!("Data.c{k}"), "=COUNT(\"Status\",\"up\")".into());
            }
            p.shapes.push(s);
        }
        let t = std::time::Instant::now();
        recalc(&mut p);
        assert!(t.elapsed().as_secs_f32() < 5.0, "took {:?}", t.elapsed());
        // The shapes first in line got their answers; the work stopped before the end.
        assert!(p.shapes[0].data.iter().any(|d| d.label == "c0"));
        assert!(!p.shapes[2999].data.iter().any(|d| d.label == "c0"));
    }

    #[test]
    fn a_formula_that_overflows_to_infinity_or_nan_never_puts_a_non_number_in_a_shape() {
        let mut p = Page::new("P".into());
        let mut a = dev(1, "x", &[]);
        let before = (a.size, a.center, a.angle, a.style.font_size, a.style.line_width);
        let nan = "=10^308*10-10^308*10";
        for cell in ["Width", "Height", "X", "Y", "Angle", "FontSize", "LineWeight"] {
            a.formulas.insert(cell.into(), nan.into());
        }
        p.shapes.push(a);
        let mut b = dev(2, "y", &[]);
        b.formulas.insert("Width".into(), "=10^308*10".into());
        p.shapes.push(b);
        recalc(&mut p);
        for s in &p.shapes {
            assert!(s.size.x.is_finite() && s.size.y.is_finite() && s.center.x.is_finite() && s.center.y.is_finite() && s.angle.is_finite() && s.style.font_size.is_finite() && s.style.line_width.is_finite(), "{:?}", (s.size, s.center, s.angle));
        }
        assert_eq!((p.shapes[0].size, p.shapes[0].center, p.shapes[0].angle, p.shapes[0].style.font_size, p.shapes[0].style.line_width), before, "the cells were left as they were");
        assert!(eval(nan, &p, &p.shapes[0]).is_err() && eval("=10^308*10", &p, &p.shapes[0]).is_err(), "the answer is refused, not passed on");
    }
}
