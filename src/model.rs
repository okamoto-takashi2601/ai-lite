use lopdf::content::Content;
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::fmt::Write as _;
use std::hash::{Hash, Hasher};

pub const OP_M: u8 = 0;
pub const OP_L: u8 = 1;
pub const OP_C: u8 = 2;
pub const OP_Z: u8 = 3;

pub const PT_TO_MM: f32 = 25.4 / 72.0;
const FLATTEN_TOL_PT: f32 = 0.05 / PT_TO_MM;

#[derive(Clone, Copy, PartialEq)]
pub struct Color {
    pub kind: u8,
    pub v: [f32; 4],
}

impl Color {
    pub const BLACK: Color = Color { kind: 1, v: [0.0; 4] };

    pub fn rgb(&self) -> [u8; 3] {
        let q = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
        match self.kind {
            1 => [q(self.v[0]); 3],
            3 => [q(self.v[0]), q(self.v[1]), q(self.v[2])],
            _ => {
                let k = 1.0 - self.v[3];
                [
                    q((1.0 - self.v[0]) * k),
                    q((1.0 - self.v[1]) * k),
                    q((1.0 - self.v[2]) * k),
                ]
            }
        }
    }

    pub fn key(&self) -> u64 {
        let mut h = self.kind as u64;
        for x in self.v {
            h = (h << 10) ^ ((x.clamp(0.0, 1.0) * 1000.0).round() as u64);
        }
        h
    }

    fn emit(&self, out: &mut String, stroke: bool) {
        let n = match self.kind {
            1 => 1,
            3 => 3,
            _ => 4,
        };
        for x in &self.v[..n] {
            let _ = write!(out, "{} ", num(*x));
        }
        out.push_str(match (self.kind, stroke) {
            (1, true) => "G\n",
            (1, false) => "g\n",
            (3, true) => "RG\n",
            (3, false) => "rg\n",
            (_, true) => "K\n",
            (_, false) => "k\n",
        });
    }
}

pub struct VPath {
    pub ops: Vec<u8>,
    pub pts: Vec<f32>,
    pub stroke: Option<Color>,
    pub fill: Option<Color>,
    pub width: f32,
    pub dash: Vec<f32>,
    pub phase: f32,
    pub even_odd: bool,
    pub bbox: [f32; 4],
    pub len: f32,
    pub est: f32,
}

pub struct TextItem {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub angle: f32,
    pub text: String,
    pub color: Color,
}

pub struct Page {
    pub paths: Vec<VPath>,
    pub labels: Vec<TextItem>,
    pub media: [f32; 4],
    pub rotate: i64,
    pub texts: usize,
    pub images: usize,
}

#[allow(clippy::too_many_arguments)]
pub fn make_path(
    ops: Vec<u8>,
    pts: Vec<f32>,
    stroke: Option<Color>,
    fill: Option<Color>,
    width: f32,
    dash: Vec<f32>,
    phase: f32,
    even_odd: bool,
) -> VPath {
        let mut bbox = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        let mut len = 0.0;
        let mut prev: Option<(f32, f32)> = None;
        for p in pts.chunks_exact(2) {
            bbox[0] = bbox[0].min(p[0]);
            bbox[1] = bbox[1].min(p[1]);
            bbox[2] = bbox[2].max(p[0]);
            bbox[3] = bbox[3].max(p[1]);
            if let Some(q) = prev {
                len += (p[0] - q.0).hypot(p[1] - q.1);
            }
            prev = Some((p[0], p[1]));
        }
        let mut est = 0.0f32;
        let mut k = 0;
        let mut p0 = (0.0f32, 0.0f32);
        for &op in &ops {
            match op {
                OP_M => {
                    p0 = (pts[k], pts[k + 1]);
                    k += 2;
                }
                OP_L => {
                    p0 = (pts[k], pts[k + 1]);
                    est += 1.0;
                    k += 2;
                }
                OP_C => {
                    let q = &pts[k..k + 6];
                    let d1 = (p0.0 - 2.0 * q[0] + q[2]).hypot(p0.1 - 2.0 * q[1] + q[3]);
                    let d2 = (q[0] - 2.0 * q[2] + q[4]).hypot(q[1] - 2.0 * q[3] + q[5]);
                    est += (6.0 * d1.max(d2) / (8.0 * FLATTEN_TOL_PT)).sqrt().ceil().max(1.0);
                    p0 = (q[4], q[5]);
                    k += 6;
                }
                _ => est += 1.0,
            }
        }
    VPath { ops, pts, stroke, fill, width, dash, phase, even_odd, bbox, len, est }
}

pub type Mat = [f32; 6];

pub fn mat_mul(a: &Mat, b: &Mat) -> Mat {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

#[derive(Clone)]
struct Gs {
    ctm: Mat,
    stroke: Color,
    fill: Color,
    width: f32,
    dash: Vec<f32>,
    phase: f32,
}

#[derive(Default)]
struct Font {
    two_byte: bool,
    uni: HashMap<u32, String>,
    w: HashMap<u32, f32>,
    dw: f32,
    first: u32,
    widths: Vec<f32>,
}

struct TextState {
    tm: Mat,
    tlm: Mat,
    font: Option<Rc<Font>>,
    fs: f32,
    tc: f32,
    tw: f32,
    th: f32,
    tl: f32,
    rise: f32,
    mode: i64,
}

const IDENT: Mat = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

enum Piece<'b> {
    Str(&'b [u8]),
    Adj(f32),
}

fn hex_val(b: &[u8]) -> u32 {
    b.iter().fold(0u32, |a, x| (a << 8) | *x as u32)
}

fn utf16(b: &[u8]) -> String {
    let u: Vec<u16> = b.chunks(2).map(|c| if c.len() == 2 { ((c[0] as u16) << 8) | c[1] as u16 } else { c[0] as u16 }).collect();
    String::from_utf16_lossy(&u)
}

fn parse_cmap(data: &[u8]) -> HashMap<u32, String> {
    enum T {
        Hex(Vec<u8>),
        Word(Vec<u8>),
        Open,
        Close,
    }
    let mut toks = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let c = data[i];
        if c == b'<' && data.get(i + 1) != Some(&b'<') {
            let j = data[i..].iter().position(|b| *b == b'>').map(|k| i + k).unwrap_or(data.len());
            let hex: Vec<u8> = data[i + 1..j].iter().filter(|b| b.is_ascii_hexdigit()).copied().collect();
            let bytes = hex
                .chunks(2)
                .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap_or("0"), 16).unwrap_or(0))
                .collect();
            toks.push(T::Hex(bytes));
            i = j + 1;
        } else if c == b'[' {
            toks.push(T::Open);
            i += 1;
        } else if c == b']' {
            toks.push(T::Close);
            i += 1;
        } else if c.is_ascii_alphabetic() {
            let j = data[i..].iter().position(|b| !b.is_ascii_alphanumeric()).map(|k| i + k).unwrap_or(data.len());
            toks.push(T::Word(data[i..j].to_vec()));
            i = j;
        } else {
            i += 1;
        }
    }
    let mut map = HashMap::new();
    let mut k = 0;
    while k < toks.len() {
        match &toks[k] {
            T::Word(w) if w == b"beginbfchar" => {
                k += 1;
                while let (Some(T::Hex(a)), Some(T::Hex(b))) = (toks.get(k), toks.get(k + 1)) {
                    map.insert(hex_val(a), utf16(b));
                    k += 2;
                }
            }
            T::Word(w) if w == b"beginbfrange" => {
                k += 1;
                while let (Some(T::Hex(lo)), Some(T::Hex(hi))) = (toks.get(k), toks.get(k + 1)) {
                    let (lo, hi) = (hex_val(lo), hex_val(hi));
                    k += 2;
                    match toks.get(k) {
                        Some(T::Hex(d)) => {
                            let base = utf16(d);
                            let first = base.chars().last().map(|c| c as u32).unwrap_or(0);
                            let prefix: String = base.chars().take(base.chars().count().saturating_sub(1)).collect();
                            for c in lo..=hi.min(lo + 65535) {
                                if let Some(ch) = char::from_u32(first + (c - lo)) {
                                    map.insert(c, format!("{prefix}{ch}"));
                                }
                            }
                            k += 1;
                        }
                        Some(T::Open) => {
                            k += 1;
                            let mut c = lo;
                            while let Some(T::Hex(d)) = toks.get(k) {
                                map.insert(c, utf16(d));
                                c += 1;
                                k += 1;
                            }
                            k += 1;
                        }
                        _ => break,
                    }
                }
            }
            _ => k += 1,
        }
    }
    map
}

struct Interp<'a> {
    doc: &'a Document,
    page: &'a mut Page,
    gs: Gs,
    stack: Vec<Gs>,
    ops: Vec<u8>,
    pts: Vec<f32>,
    cur: (f32, f32),
    start: (f32, f32),
    fonts: HashMap<ObjectId, Rc<Font>>,
    ts: TextState,
}

fn fl(o: &Object) -> Option<f32> {
    match o {
        Object::Integer(i) => Some(*i as f32),
        Object::Real(r) => Some(*r as f32),
        _ => None,
    }
}

fn dict_of<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Dictionary> {
    match doc.dereference(o).ok()?.1 {
        Object::Dictionary(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

impl<'a> Interp<'a> {
    fn pt(&self, x: f32, y: f32) -> (f32, f32) {
        let m = &self.gs.ctm;
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }

    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.ops.push(OP_M);
        self.pts.extend([p.0, p.1]);
        self.cur = p;
        self.start = p;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.ops.push(OP_L);
        self.pts.extend([p.0, p.1]);
        self.cur = p;
    }

    fn curve_to(&mut self, a: (f32, f32), b: (f32, f32), c: (f32, f32)) {
        self.ops.push(OP_C);
        self.pts.extend([a.0, a.1, b.0, b.1, c.0, c.1]);
        self.cur = c;
    }

    fn close(&mut self) {
        self.ops.push(OP_Z);
        self.cur = self.start;
    }

    fn paint(&mut self, stroke: bool, fill: bool, eo: bool) {
        let ops = std::mem::take(&mut self.ops);
        let pts = std::mem::take(&mut self.pts);
        if ops.is_empty() || !(stroke || fill) {
            return;
        }
        let m = &self.gs.ctm;
        let scale = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
        self.page.paths.push(make_path(
            ops,
            pts,
            stroke.then_some(self.gs.stroke),
            fill.then_some(self.gs.fill),
            self.gs.width * scale,
            self.gs.dash.iter().map(|d| d * scale).collect(),
            self.gs.phase * scale,
            eo,
        ));
    }

    fn text_move(&mut self, tx: f32, ty: f32) {
        self.ts.tlm = mat_mul(&[1.0, 0.0, 0.0, 1.0, tx, ty], &self.ts.tlm);
        self.ts.tm = self.ts.tlm;
    }

    fn load_font(&mut self, name: Option<&Object>, res: Option<&Dictionary>) -> Option<Rc<Font>> {
        let name = name?.as_name().ok()?;
        let fo = res?.get(b"Font").ok().and_then(|o| dict_of(self.doc, o))?.get(name).ok()?;
        let (id, obj) = self.doc.dereference(fo).ok()?;
        if let Some(id) = id {
            if let Some(f) = self.fonts.get(&id) {
                return Some(f.clone());
            }
        }
        let Object::Dictionary(d) = obj else { return None };
        let mut f = Font { dw: 1000.0, ..Default::default() };
        let sub = d.get(b"Subtype").ok().and_then(|o| o.as_name().ok());
        if sub == Some(b"Type0") {
            f.two_byte = true;
            let desc = d
                .get(b"DescendantFonts")
                .ok()
                .and_then(|o| self.doc.dereference(o).ok())
                .and_then(|(_, o)| if let Object::Array(a) = o { a.first() } else { None })
                .and_then(|o| dict_of(self.doc, o));
            if let Some(dd) = desc {
                if let Some(w) = dd.get(b"DW").ok().and_then(fl) {
                    f.dw = w;
                }
                if let Some(Object::Array(w)) = dd.get(b"W").ok().and_then(|o| self.doc.dereference(o).ok()).map(|(_, o)| o) {
                    let num = |o: &Object| self.doc.dereference(o).ok().and_then(|(_, o)| fl(o));
                    let mut i = 0;
                    while i < w.len() {
                        let Some(c) = num(&w[i]) else { break };
                        match w.get(i + 1).and_then(|o| self.doc.dereference(o).ok()).map(|(_, o)| o) {
                            Some(Object::Array(list)) => {
                                for (k, x) in list.iter().enumerate() {
                                    if let Some(v) = num(x) {
                                        f.w.insert(c as u32 + k as u32, v);
                                    }
                                }
                                i += 2;
                            }
                            _ => {
                                let (Some(c2), Some(v)) = (w.get(i + 1).and_then(num), w.get(i + 2).and_then(num)) else { break };
                                for cc in (c as u32)..=(c2 as u32).min(c as u32 + 65535) {
                                    f.w.insert(cc, v);
                                }
                                i += 3;
                            }
                        }
                    }
                }
            }
        } else {
            f.first = d.get(b"FirstChar").ok().and_then(fl).unwrap_or(0.0) as u32;
            if let Some(Object::Array(w)) = d.get(b"Widths").ok().and_then(|o| self.doc.dereference(o).ok()).map(|(_, o)| o) {
                f.widths = w.iter().map(|o| self.doc.dereference(o).ok().and_then(|(_, o)| fl(o)).unwrap_or(500.0)).collect();
            }
            f.dw = 500.0;
        }
        if let Some(Object::Stream(st)) = d.get(b"ToUnicode").ok().and_then(|o| self.doc.dereference(o).ok()).map(|(_, o)| o) {
            if let Ok(data) = st.decompressed_content() {
                f.uni = parse_cmap(&data);
            }
        }
        let rc = Rc::new(f);
        if let Some(id) = id {
            self.fonts.insert(id, rc.clone());
        }
        Some(rc)
    }

    fn show(&mut self, pieces: &[Piece]) {
        let Some(font) = self.ts.font.clone() else { return };
        let ts = &self.ts;
        let trm = mat_mul(&[ts.fs * ts.th, 0.0, 0.0, ts.fs, 0.0, ts.rise], &mat_mul(&ts.tm, &self.gs.ctm));
        let (fs, tc, tw, th) = (ts.fs, ts.tc, ts.tw, ts.th);
        let mut text = String::new();
        let mut tm = self.ts.tm;
        for p in pieces {
            match p {
                Piece::Adj(v) => tm = mat_mul(&[1.0, 0.0, 0.0, 1.0, -v / 1000.0 * fs * th, 0.0], &tm),
                Piece::Str(b) => {
                    let step = if font.two_byte { 2 } else { 1 };
                    for ch in b.chunks(step) {
                        let code = hex_val(ch);
                        match font.uni.get(&code) {
                            Some(t) => text.push_str(t),
                            None if !font.two_byte && (32..127).contains(&code) => text.push(code as u8 as char),
                            None => {}
                        }
                        let w = if font.two_byte {
                            font.w.get(&code).copied().unwrap_or(font.dw)
                        } else {
                            font.widths.get(code.wrapping_sub(font.first) as usize).copied().unwrap_or(font.dw)
                        };
                        let space = if !font.two_byte && code == 32 { tw } else { 0.0 };
                        tm = mat_mul(&[1.0, 0.0, 0.0, 1.0, (w / 1000.0 * fs + tc + space) * th, 0.0], &tm);
                    }
                }
            }
        }
        self.ts.tm = tm;
        if self.ts.mode == 3 || text.trim().is_empty() {
            return;
        }
        let size = (trm[2] * trm[2] + trm[3] * trm[3]).sqrt();
        self.page.labels.push(TextItem {
            x: trm[4],
            y: trm[5],
            size,
            angle: trm[1].atan2(trm[0]),
            text,
            color: self.gs.fill,
        });
    }

    fn set_color(&mut self, args: &[Object], stroke: bool) {
        let v: Vec<f32> = args.iter().filter_map(fl).collect();
        let c = match v.len() {
            1 => Color { kind: 1, v: [v[0], 0.0, 0.0, 0.0] },
            3 => Color { kind: 3, v: [v[0], v[1], v[2], 0.0] },
            4 => Color { kind: 4, v: [v[0], v[1], v[2], v[3]] },
            _ => return,
        };
        if stroke {
            self.gs.stroke = c;
        } else {
            self.gs.fill = c;
        }
    }

    fn set_dash(&mut self, arr: &Object, phase: &Object) {
        if let Object::Array(a) = arr {
            self.gs.dash = a.iter().filter_map(fl).collect();
            if self.gs.dash.iter().all(|d| *d <= 0.0) {
                self.gs.dash.clear();
            }
            self.gs.phase = fl(phase).unwrap_or(0.0);
        }
    }

    fn run(&mut self, data: &[u8], res: Option<&Dictionary>, depth: u32) {
        let Ok(content) = Content::decode(data) else { return };
        let base_stack = self.stack.len();
        for op in &content.operations {
            let a = &op.operands;
            let n = |i: usize| a.get(i).and_then(fl).unwrap_or(0.0);
            match op.operator.as_str() {
                "q" => self.stack.push(self.gs.clone()),
                "Q" => {
                    if self.stack.len() > base_stack {
                        self.gs = self.stack.pop().unwrap();
                    }
                }
                "cm" => {
                    let m = [n(0), n(1), n(2), n(3), n(4), n(5)];
                    self.gs.ctm = mat_mul(&m, &self.gs.ctm);
                }
                "w" => self.gs.width = n(0),
                "d" if a.len() >= 2 => self.set_dash(&a[0], &a[1]),
                "gs" => {
                    let name = a.first().and_then(|o| o.as_name().ok());
                    let egs = res
                        .and_then(|r| r.get(b"ExtGState").ok())
                        .and_then(|o| dict_of(self.doc, o))
                        .and_then(|d| d.get(name?).ok())
                        .and_then(|o| dict_of(self.doc, o));
                    if let Some(d) = egs {
                        if let Some(w) = d.get(b"LW").ok().and_then(fl) {
                            self.gs.width = w;
                        }
                        if let Ok(Object::Array(da)) = d.get(b"D") {
                            if da.len() >= 2 {
                                let (x, y) = (da[0].clone(), da[1].clone());
                                self.set_dash(&x, &y);
                            }
                        }
                    }
                }
                "m" => self.move_to(n(0), n(1)),
                "l" => self.line_to(n(0), n(1)),
                "c" => {
                    let (p1, p2, p3) = (self.pt(n(0), n(1)), self.pt(n(2), n(3)), self.pt(n(4), n(5)));
                    self.curve_to(p1, p2, p3);
                }
                "v" => {
                    let (p2, p3) = (self.pt(n(0), n(1)), self.pt(n(2), n(3)));
                    self.curve_to(self.cur, p2, p3);
                }
                "y" => {
                    let (p1, p3) = (self.pt(n(0), n(1)), self.pt(n(2), n(3)));
                    self.curve_to(p1, p3, p3);
                }
                "h" => self.close(),
                "re" => {
                    let (x, y, w, h) = (n(0), n(1), n(2), n(3));
                    self.move_to(x, y);
                    self.line_to(x + w, y);
                    self.line_to(x + w, y + h);
                    self.line_to(x, y + h);
                    self.close();
                }
                "S" => self.paint(true, false, false),
                "s" => {
                    self.close();
                    self.paint(true, false, false);
                }
                "f" | "F" => self.paint(false, true, false),
                "f*" => self.paint(false, true, true),
                "B" => self.paint(true, true, false),
                "B*" => self.paint(true, true, true),
                "b" => {
                    self.close();
                    self.paint(true, true, false);
                }
                "b*" => {
                    self.close();
                    self.paint(true, true, true);
                }
                "n" => {
                    self.ops.clear();
                    self.pts.clear();
                }
                "G" | "RG" | "K" | "SC" | "SCN" => self.set_color(a, true),
                "g" | "rg" | "k" | "sc" | "scn" => self.set_color(a, false),
                "BT" => {
                    self.ts.tm = IDENT;
                    self.ts.tlm = IDENT;
                }
                "Tf" => {
                    self.ts.fs = n(1);
                    self.ts.font = self.load_font(a.first(), res);
                }
                "Tm" => {
                    self.ts.tm = [n(0), n(1), n(2), n(3), n(4), n(5)];
                    self.ts.tlm = self.ts.tm;
                }
                "Td" => self.text_move(n(0), n(1)),
                "TD" => {
                    self.ts.tl = -n(1);
                    self.text_move(n(0), n(1));
                }
                "T*" => self.text_move(0.0, -self.ts.tl),
                "TL" => self.ts.tl = n(0),
                "Tc" => self.ts.tc = n(0),
                "Tw" => self.ts.tw = n(0),
                "Tz" => self.ts.th = n(0) / 100.0,
                "Ts" => self.ts.rise = n(0),
                "Tr" => self.ts.mode = n(0) as i64,
                "Tj" => {
                    self.page.texts += 1;
                    if let Some(Object::String(b, _)) = a.first() {
                        self.show(&[Piece::Str(b)]);
                    }
                }
                "'" => {
                    self.page.texts += 1;
                    self.text_move(0.0, -self.ts.tl);
                    if let Some(Object::String(b, _)) = a.first() {
                        self.show(&[Piece::Str(b)]);
                    }
                }
                "\"" => {
                    self.page.texts += 1;
                    self.ts.tw = n(0);
                    self.ts.tc = n(1);
                    self.text_move(0.0, -self.ts.tl);
                    if let Some(Object::String(b, _)) = a.get(2) {
                        self.show(&[Piece::Str(b)]);
                    }
                }
                "TJ" => {
                    self.page.texts += 1;
                    if let Some(Object::Array(arr)) = a.first() {
                        let pieces: Vec<Piece> = arr
                            .iter()
                            .filter_map(|o| match o {
                                Object::String(b, _) => Some(Piece::Str(b)),
                                o => fl(o).map(Piece::Adj),
                            })
                            .collect();
                        self.show(&pieces);
                    }
                }
                "sh" | "BI" => self.page.images += 1,
                "Do" if depth < 8 => self.do_xobject(a.first(), res, depth),
                _ => {}
            }
        }
        self.stack.truncate(base_stack);
    }

    fn do_xobject(&mut self, name: Option<&Object>, res: Option<&Dictionary>, depth: u32) {
        let Some(name) = name.and_then(|o| o.as_name().ok()) else { return };
        let Some(xo) = res
            .and_then(|r| r.get(b"XObject").ok())
            .and_then(|o| dict_of(self.doc, o))
            .and_then(|d| d.get(name).ok())
        else {
            return;
        };
        let Ok((_, Object::Stream(s))) = self.doc.dereference(xo) else { return };
        if s.dict.get(b"Subtype").ok().and_then(|o| o.as_name().ok()) != Some(b"Form") {
            self.page.images += 1;
            return;
        }
        let Ok(data) = s.decompressed_content() else { return };
        let saved = self.gs.clone();
        if let Ok(Object::Array(m)) = s.dict.get(b"Matrix") {
            let v: Vec<f32> = m.iter().filter_map(fl).collect();
            if v.len() == 6 {
                self.gs.ctm = mat_mul(&[v[0], v[1], v[2], v[3], v[4], v[5]], &self.gs.ctm);
            }
        }
        let fres = s.dict.get(b"Resources").ok().and_then(|o| dict_of(self.doc, o)).or(res);
        self.run(&data, fres, depth + 1);
        self.gs = saved;
    }
}

fn inherited(doc: &Document, mut id: ObjectId, key: &[u8]) -> Option<Object> {
    for _ in 0..32 {
        let d = doc.get_dictionary(id).ok()?;
        if let Ok(o) = d.get(key) {
            return doc.dereference(o).ok().map(|(_, o)| o.clone());
        }
        id = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn rect_of(o: &Object) -> Option<[f32; 4]> {
    let Object::Array(a) = o else { return None };
    let v: Vec<f32> = a
        .iter()
        .filter_map(|x| fl(x).or_else(|| None))
        .collect();
    (v.len() == 4).then(|| [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])])
}

pub fn load(bytes: &[u8]) -> Result<Page, String> {
    let pdf = load_pdf(bytes);
    if let Ok(p) = &pdf {
        if !p.paths.is_empty() {
            return pdf;
        }
    }
    if let Ok(p) = crate::eps::load(bytes) {
        return Ok(p);
    }
    match pdf {
        Err(e) if e != "NOPDF" => Err(e),
        Err(_) => Err("NOEPS".into()),
        ok => ok,
    }
}

fn load_pdf(bytes: &[u8]) -> Result<Page, String> {
    let start = bytes
        .windows(5)
        .position(|w| w == b"%PDF-")
        .ok_or("NOPDF")?;
    let doc = Document::load_mem(&bytes[start..]).map_err(|e| format!("Không đọc được file: {e}"))?;
    let pid = *doc.get_pages().values().next().ok_or("File không có trang nào")?;

    let media = inherited(&doc, pid, b"CropBox")
        .and_then(|o| rect_of(&o))
        .or_else(|| inherited(&doc, pid, b"MediaBox").and_then(|o| rect_of(&o)))
        .unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let rotate = inherited(&doc, pid, b"Rotate")
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0);

    let content = doc.get_page_content(pid);
    let res_obj = inherited(&doc, pid, b"Resources");
    let res = res_obj.as_ref().and_then(|o| dict_of(&doc, o));

    let mut page = Page { paths: Vec::new(), labels: Vec::new(), media, rotate, texts: 0, images: 0 };
    let mut it = Interp {
        doc: &doc,
        page: &mut page,
        gs: Gs {
            ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            stroke: Color::BLACK,
            fill: Color::BLACK,
            width: 1.0,
            dash: Vec::new(),
            phase: 0.0,
        },
        stack: Vec::new(),
        ops: Vec::new(),
        pts: Vec::new(),
        cur: (0.0, 0.0),
        start: (0.0, 0.0),
        fonts: HashMap::new(),
        ts: TextState { tm: IDENT, tlm: IDENT, font: None, fs: 0.0, tc: 0.0, tw: 0.0, th: 1.0, tl: 0.0, rise: 0.0, mode: 0 },
    };
    it.run(&content, res, 0);
    Ok(page)
}

pub fn duplicates(page: &Page, alive: &[bool]) -> Vec<u32> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (i, p) in page.paths.iter().enumerate() {
        if !alive[i] {
            continue;
        }
        let mut h = DefaultHasher::new();
        p.ops.hash(&mut h);
        for x in &p.pts {
            ((x * 100.0).round() as i32).hash(&mut h);
        }
        p.stroke.map(|c| c.key()).hash(&mut h);
        p.fill.map(|c| c.key()).hash(&mut h);
        if !seen.insert(h.finish()) {
            out.push(i as u32);
        }
    }
    out
}

fn num(x: f32) -> String {
    let s = format!("{x:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" { "0".into() } else { s.into() }
}

pub fn save(page: &Page, alive: &[bool], strokes_only: bool, file: &std::path::Path) -> Result<usize, String> {
    let mut out = String::with_capacity(1 << 20);
    let mut cs: Option<Color> = None;
    let mut cf: Option<Color> = None;
    let mut cw = 1.0f32;
    let mut cd: (Vec<f32>, f32) = (Vec::new(), 0.0);
    let mut written = 0;
    for (i, p) in page.paths.iter().enumerate() {
        if !alive[i] || (strokes_only && p.stroke.is_none()) {
            continue;
        }
        let stroke = p.stroke;
        let fill = if strokes_only { None } else { p.fill };
        if let Some(c) = stroke {
            if cs != Some(c) {
                c.emit(&mut out, true);
                cs = Some(c);
            }
            if (cw - p.width).abs() > 1e-4 {
                let _ = writeln!(out, "{} w", num(p.width));
                cw = p.width;
            }
            if cd.0 != p.dash || (cd.1 - p.phase).abs() > 1e-4 {
                let d: Vec<String> = p.dash.iter().map(|x| num(*x)).collect();
                let _ = writeln!(out, "[{}] {} d", d.join(" "), num(p.phase));
                cd = (p.dash.clone(), p.phase);
            }
        }
        if let Some(c) = fill {
            if cf != Some(c) {
                c.emit(&mut out, false);
                cf = Some(c);
            }
        }
        let mut k = 0;
        for &op in &p.ops {
            match op {
                OP_M => {
                    let _ = writeln!(out, "{} {} m", num(p.pts[k]), num(p.pts[k + 1]));
                    k += 2;
                }
                OP_L => {
                    let _ = writeln!(out, "{} {} l", num(p.pts[k]), num(p.pts[k + 1]));
                    k += 2;
                }
                OP_C => {
                    let _ = writeln!(
                        out,
                        "{} {} {} {} {} {} c",
                        num(p.pts[k]), num(p.pts[k + 1]), num(p.pts[k + 2]),
                        num(p.pts[k + 3]), num(p.pts[k + 4]), num(p.pts[k + 5])
                    );
                    k += 6;
                }
                _ => out.push_str("h\n"),
            }
        }
        out.push_str(match (stroke.is_some(), fill.is_some(), p.even_odd) {
            (true, true, false) => "B\n",
            (true, true, true) => "B*\n",
            (true, false, _) => "S\n",
            (false, true, false) => "f\n",
            _ => "f*\n",
        });
        written += 1;
    }

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut stream = Stream::new(dictionary! {}, out.into_bytes());
    let _ = stream.compress();
    let content_id = doc.add_object(stream);
    let m = page.media;
    let mut pd = dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![m[0].into(), m[1].into(), m[2].into(), m[3].into()],
        "Resources" => dictionary! {},
        "Contents" => content_id,
    };
    if page.rotate != 0 {
        pd.set("Rotate", page.rotate);
    }
    let page_id = doc.add_object(pd);
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", root);
    doc.save(file).map_err(|e| format!("Không lưu được: {e}"))?;
    Ok(written)
}
