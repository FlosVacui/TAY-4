//! SVG диаграммы из ядра (п. 3 ADR, 2.4): ЛАЧХ/ЛФЧХ и Найквист.
//!
//! Файл строится детерминированно: числа печатаются с фиксированным числом
//! знаков, шрифт задан именем (KaTeX_Main, KaTeX_Math), порядок элементов
//! фиксирован. Одинаковый вход даёт одинаковые байты на любой ОС.

use crate::{System, nice_ticks};
use std::fmt::Write;

/// Размер листа диаграммы в точках SVG (1 точка = 1/96 дюйма, usvg).
pub const W: f64 = 800.0;
pub const H: f64 = 560.0;

fn num(x: f64) -> String {
    // две цифры после запятой; −0 печатаем как 0
    let s = format!("{:.2}", x);
    if s == "-0.00" { "0.00".into() } else { s }
}

fn label(v: f64, step: f64) -> String {
    let d = if step >= 1.0 { 0 } else { (-libm::floor(libm::log10(step))) as usize };
    let s = format!("{:.*}", d, v);
    let s = if s.starts_with('-') && s[1..].chars().all(|c| c == '0' || c == '.') { s[1..].to_string() } else { s };
    s.replace('-', "\u{2212}")
}

struct Pane {
    x0: f64,
    y0: f64,
    w: f64,
    h: f64,
    xmin: f64,
    xmax: f64,
    ymin: f64,
    ymax: f64,
}

impl Pane {
    fn px(&self, x: f64) -> f64 {
        self.x0 + (x - self.xmin) / (self.xmax - self.xmin) * self.w
    }
    fn py(&self, y: f64) -> f64 {
        self.y0 + self.h - (y - self.ymin) / (self.ymax - self.ymin) * self.h
    }
}

fn frame(s: &mut String, p: &Pane, xname: &str, yname: &str, xlog: bool) {
    let _ = writeln!(
        s,
        r##"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="#000" stroke-width="1"/>"##,
        num(p.x0),
        num(p.y0),
        num(p.w),
        num(p.h)
    );
    let mx = 2usize.max((p.w / 80.0) as usize);
    let my = 2usize.max((p.h / 50.0) as usize);
    let (sx, tx) = nice_ticks(p.xmin, p.xmax, mx);
    let (sy, ty) = nice_ticks(p.ymin, p.ymax, my);
    for &t in &tx {
        let x = p.px(t);
        let _ = writeln!(
            s,
            r##"<line x1="{0}" y1="{1}" x2="{0}" y2="{2}" stroke="#bbb" stroke-width="0.5"/>"##,
            num(x),
            num(p.y0),
            num(p.y0 + p.h)
        );
        let txt = if xlog {
            // подпись 10^k словами без надстрочного: «1e−2» → 0.01 и т. п.
            label(libm::pow(10.0, t), if t < 0.0 { libm::pow(10.0, t) } else { 1.0 })
        } else {
            label(t, sx)
        };
        let _ = writeln!(
            s,
            r##"<text x="{}" y="{}" font-family="KaTeX_Main" font-size="12" text-anchor="middle">{}</text>"##,
            num(x),
            num(p.y0 + p.h + 14.0),
            txt
        );
    }
    for &t in &ty {
        let y = p.py(t);
        let _ = writeln!(
            s,
            r##"<line x1="{1}" y1="{0}" x2="{2}" y2="{0}" stroke="#bbb" stroke-width="0.5"/>"##,
            num(y),
            num(p.x0),
            num(p.x0 + p.w)
        );
        let _ = writeln!(
            s,
            r##"<text x="{}" y="{}" font-family="KaTeX_Main" font-size="12" text-anchor="end">{}</text>"##,
            num(p.x0 - 4.0),
            num(y + 4.0),
            label(t, sy)
        );
    }
    let _ = writeln!(
        s,
        r##"<text x="{}" y="{}" font-family="KaTeX_Math" font-size="14" text-anchor="end">{}</text>"##,
        num(p.x0 + p.w),
        num(p.y0 + p.h + 30.0),
        xname
    );
    let _ = writeln!(
        s,
        r##"<text x="{}" y="{}" font-family="KaTeX_Main" font-size="14">{}</text>"##,
        num(p.x0),
        num(p.y0 - 6.0),
        yname
    );
}

fn polyline(s: &mut String, p: &Pane, xs: &[f64], ys: &[f64], color: &str) {
    let mut d = String::with_capacity(xs.len() * 16);
    let mut first = true;
    for (&x, &y) in xs.iter().zip(ys) {
        if !x.is_finite() || !y.is_finite() {
            first = true;
            continue;
        }
        let (px, py) = (p.px(x), p.py(y));
        if !(-1e4..1e4).contains(&px) || !(-1e4..1e4).contains(&py) {
            first = true;
            continue;
        }
        let _ = write!(d, "{}{} {} ", if first { "M" } else { "L" }, num(px), num(py));
        first = false;
    }
    let _ = writeln!(
        s,
        r##"<path d="{}" fill="none" stroke="{}" stroke-width="1.5" stroke-linejoin="round"/>"##,
        d.trim_end(),
        color
    );
}

fn bounds(v: &[f64]) -> (f64, f64) {
    let mut a = f64::INFINITY;
    let mut b = f64::NEG_INFINITY;
    for &x in v {
        if x.is_finite() {
            a = a.min(x);
            b = b.max(x);
        }
    }
    if a > b { (0.0, 1.0) } else { (a, b) }
}

fn pad(a: f64, b: f64) -> (f64, f64) {
    let d = (b - a).max(1e-12) * 0.05;
    (a - d, b + d)
}

fn header(title: &str) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{0}" height="{1}" viewBox="0 0 {0} {1}">"##,
        W, H
    );
    let _ = writeln!(s, r##"<rect width="{}" height="{}" fill="#fff"/>"##, W, H);
    let _ = writeln!(
        s,
        r##"<text x="{}" y="22" font-family="KaTeX_Main" font-size="16" text-anchor="middle">{}</text>"##,
        num(W / 2.0),
        title
    );
    s
}

/// ЛАЧХ и ЛФЧХ одна под другой; ось частот — lg ω.
pub fn bode(sys: &System, n: usize, wmin: f64, wmax: f64) -> String {
    let d = sys.freq(n, wmin, wmax);
    let lw: Vec<f64> = d[..n].iter().map(|&w| libm::log10(w)).collect();
    let (l, ph) = (&d[n..2 * n], &d[2 * n..3 * n]);
    let (la, lb) = pad(bounds(l).0, bounds(l).1);
    let (pa, pb) = pad(bounds(ph).0, bounds(ph).1);
    let (xa, xb) = (libm::log10(wmin), libm::log10(wmax));
    let mut s = header("Bode: L(\u{03C9}), \u{03C6}(\u{03C9})");
    let top = Pane { x0: 70.0, y0: 40.0, w: 700.0, h: 210.0, xmin: xa, xmax: xb, ymin: la, ymax: lb };
    let bot = Pane { x0: 70.0, y0: 300.0, w: 700.0, h: 210.0, xmin: xa, xmax: xb, ymin: pa, ymax: pb };
    frame(&mut s, &top, "\u{03C9}", "L, dB", true);
    polyline(&mut s, &top, &lw, l, "#1f4e9c");
    frame(&mut s, &bot, "\u{03C9}", "phase, deg", true);
    polyline(&mut s, &bot, &lw, ph, "#b03a2e");
    s.push_str("</svg>\n");
    s
}

/// Годограф Найквиста U(ω) + jV(ω) с точкой (−1; j0).
pub fn nyquist(sys: &System, n: usize, wmin: f64, wmax: f64) -> String {
    let d = sys.freq(n, wmin, wmax);
    let (u, v) = (&d[3 * n..4 * n], &d[4 * n..5 * n]);
    let (ua, ub) = bounds(u);
    let (va, vb) = bounds(v);
    let (ua, ub) = pad(ua.min(-1.0), ub.max(0.0));
    let (va, vb) = pad(va.min(0.0), vb.max(0.0));
    let mut s = header("Nyquist: W(j\u{03C9})");
    let p = Pane { x0: 70.0, y0: 40.0, w: 700.0, h: 470.0, xmin: ua, xmax: ub, ymin: va, ymax: vb };
    frame(&mut s, &p, "Re", "Im", false);
    polyline(&mut s, &p, u, v, "#1f4e9c");
    let _ = writeln!(
        s,
        r##"<circle cx="{}" cy="{}" r="3" fill="#000"/>"##,
        num(p.px(-1.0)),
        num(p.py(0.0))
    );
    s.push_str("</svg>\n");
    s
}
