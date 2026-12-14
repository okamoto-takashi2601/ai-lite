use crate::model::{make_path, mat_mul, Color, Mat, Page, OP_C, OP_L, OP_M, OP_Z};

enum Tok<'a> {
    Num(f32),
    Op(&'a [u8]),
    Open,
    Close,
}

fn lex(t: &[u8]) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    let n = t.len();
    let mut i = 0;
    while i < n {
        let c = t[i];
        match c {
            b'%' => {
                while i < n && t[i] != b'\n' && t[i] != b'\r' {
                    i += 1;
                }
            }
            b'(' => {
                let mut depth = 1;
                i += 1;
                while i < n && depth > 0 {
                    match t[i] {
                        b'\\' => i += 1,
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    i += 1;
                }
            }
            b'{' => {
                let mut depth = 1;
                i += 1;
                while i < n && depth > 0 {
                    match t[i] {
                        b'{' => depth += 1,
                        b'}' => depth -= 1,
                        _ => {}
                    }
                    i += 1;
                }
            }
            b'[' => {
                out.push(Tok::Open);
                i += 1;
            }
            b']' => {
                out.push(Tok::Close);
                i += 1;
            }
            c if c.is_ascii_whitespace() => i += 1,
            _ => {
                let j = i + t[i..]
                    .iter()
                    .position(|b| b.is_ascii_whitespace() || b"[]()%{}".contains(b))
                    .unwrap_or(n - i);
                let w = &t[i..j];
                i = j.max(i + 1);
                match std::str::from_utf8(w).ok().and_then(|s| s.parse::<f32>().ok()) {
                    Some(v) if w[0].is_ascii_digit() || b"+-.".contains(&w[0]) => out.push(Tok::Num(v)),
                    _ => out.push(Tok::Op(w)),
                }
            }
        }
    }
    out
}

fn find(h: &[u8], needle: &[u8]) -> Option<usize> {
    h.windows(needle.len()).position(|w| w == needle)
}

fn strip_regions(t: &[u8]) -> Vec<u8> {
    let pairs: [(&[u8], &[u8]); 3] = [
        (b"%ADOBeginSubsetFont", b"%ADOEndSubsetFont"),
        (b"%%BeginData", b"%%EndData"),
        (b"%%BeginBinary", b"%%EndBinary"),
    ];
    let mut out = t.to_vec();
    for (b, e) in pairs {
        while let Some(i) = find(&out, b) {
            let j = find(&out[i..], e).map(|k| i + k + e.len()).unwrap_or(out.len());
            out.drain(i..j);
        }
    }
    out
}

fn bounding_box(t: &[u8]) -> Option<[f32; 4]> {
    for key in [&b"%%HiResBoundingBox:"[..], b"%%BoundingBox:"] {
        if let Some(p) = find(t, key) {
            let line = &t[p + key.len()..];
            let end = line.iter().position(|b| *b == b'\n' || *b == b'\r').unwrap_or(line.len());
            let v: Vec<f32> = String::from_utf8_lossy(&line[..end])
                .split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect();
            if v.len() == 4 && v[2] > v[0] && v[3] > v[1] {
                return Some([v[0], v[1], v[2], v[3]]);
            }
        }
    }
    None
}

fn tf(m: &Mat, x: f32, y: f32) -> [f32; 2] {
    [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
}

fn cmyk(a: f32, b: f32, c: f32, d: f32) -> Color {
    Color { kind: 4, v: [a, b, c, d] }
}

pub fn load(bytes: &[u8]) -> Result<Page, String> {
    let mut data = bytes;
    if data.starts_with(&[0xC5, 0xD0, 0xD3, 0xC6]) && data.len() >= 12 {
        let off = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
        let len = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
        data = data.get(off..off + len).ok_or("NOEPS")?;
    }
    if !data.starts_with(b"%!PS-Adobe") {
        return Err("NOEPS".into());
    }
    let start = find(data, b"%%EndPageSetup").or_else(|| find(data, b"%%EndSetup")).unwrap_or(0);
    let end = [find(data, b"%%PageTrailer"), find(data, b"%%Trailer")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(data.len())
        .max(start);
    let body = strip_regions(&data[start..end]);
    let toks = lex(&body);

    let mut page = Page {
        paths: Vec::new(),
        labels: Vec::new(),
        media: bounding_box(data).unwrap_or([0.0, 0.0, 612.0, 792.0]),
        rotate: 0,
        texts: 0,
        images: 0,
    };

    let mut stroke = Color::BLACK;
    let mut fill = Color::BLACK;
    let mut width = 1.0f32;
    let mut dash: Vec<f32> = Vec::new();
    let mut phase = 0.0f32;
    let (mut cx, mut cy, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut ops: Vec<u8> = Vec::new();
    let mut pts: Vec<f32> = Vec::new();
    let mut stack: Vec<f32> = Vec::new();
    let mut arr: Option<Vec<f32>> = None;
    let mut last_arr: Vec<f32> = Vec::new();
    let mut ctm: Mat = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut gstack: Vec<(Mat, Color, Color, f32, Vec<f32>, f32)> = Vec::new();
    let mut comps: Vec<f32> = Vec::new();
    let mut want_comps = false;

    macro_rules! pop {
        () => {
            stack.pop().unwrap_or(0.0)
        };
    }

    let mut paint = |stroke_on: bool, fill_on: bool, close: bool, ops: &mut Vec<u8>, pts: &mut Vec<f32>, stroke: Color, fill: Color, width: f32, dash: &Vec<f32>, phase: f32, ctm: &Mat| {
        let mut o = std::mem::take(ops);
        let p = std::mem::take(pts);
        if o.is_empty() || !(stroke_on || fill_on) {
            return;
        }
        if close && o.last() != Some(&OP_Z) {
            o.push(OP_Z);
        }
        let sc = (ctm[0] * ctm[3] - ctm[1] * ctm[2]).abs().sqrt();
        page.paths.push(make_path(
            o,
            p,
            stroke_on.then_some(stroke),
            fill_on.then_some(fill),
            width * sc,
            dash.iter().map(|d| d * sc).collect(),
            phase * sc,
            false,
        ));
    };

    for t in &toks {
        match t {
            Tok::Num(v) => match &mut arr {
                Some(a) => a.push(*v),
                None => stack.push(*v),
            },
            Tok::Open => arr = Some(Vec::new()),
            Tok::Close => {
                if let Some(a) = arr.take() {
                    if want_comps {
                        comps = a;
                        want_comps = false;
                    } else {
                        last_arr = a;
                    }
                }
            }
            Tok::Op(op) => {
                match *op {
                    b"m" | b"mo" => {
                        let (y, x) = (pop!(), pop!());
                        ops.push(OP_M);
                        pts.extend(tf(&ctm, x, y));
                        (cx, cy, sx, sy) = (x, y, x, y);
                    }
                    b"l" | b"L" | b"li" => {
                        let (y, x) = (pop!(), pop!());
                        ops.push(OP_L);
                        pts.extend(tf(&ctm, x, y));
                        (cx, cy) = (x, y);
                    }
                    b"c" | b"C" | b"cv" => {
                        let (y3, x3, y2, x2, y1, x1) = (pop!(), pop!(), pop!(), pop!(), pop!(), pop!());
                        ops.push(OP_C);
                        pts.extend(tf(&ctm, x1, y1));
                        pts.extend(tf(&ctm, x2, y2));
                        pts.extend(tf(&ctm, x3, y3));
                        (cx, cy) = (x3, y3);
                    }
                    b"v" | b"V" => {
                        let (y3, x3, y2, x2) = (pop!(), pop!(), pop!(), pop!());
                        ops.push(OP_C);
                        pts.extend(tf(&ctm, cx, cy));
                        pts.extend(tf(&ctm, x2, y2));
                        pts.extend(tf(&ctm, x3, y3));
                        (cx, cy) = (x3, y3);
                    }
                    b"y" | b"Y" => {
                        let (y3, x3, y1, x1) = (pop!(), pop!(), pop!(), pop!());
                        ops.push(OP_C);
                        pts.extend(tf(&ctm, x1, y1));
                        pts.extend(tf(&ctm, x3, y3));
                        pts.extend(tf(&ctm, x3, y3));
                        (cx, cy) = (x3, y3);
                    }
                    b"h" | b"H" | b"cp" => {
                        if !ops.is_empty() {
                            ops.push(OP_Z);
                            (cx, cy) = (sx, sy);
                        }
                    }
                    b"s" => paint(true, false, true, &mut ops, &mut pts, stroke, fill, width, &dash, phase, &ctm),
                    b"S" | b"@" => paint(true, false, false, &mut ops, &mut pts, stroke, fill, width, &dash, phase, &ctm),
                    b"b" => paint(true, true, true, &mut ops, &mut pts, stroke, fill, width, &dash, phase, &ctm),
                    b"B" => paint(true, true, false, &mut ops, &mut pts, stroke, fill, width, &dash, phase, &ctm),
                    b"f" | b"F" | b"f*" | b"F*" => paint(false, true, false, &mut ops, &mut pts, stroke, fill, width, &dash, phase, &ctm),
                    b"n" | b"N" | b"np" | b"clp" | b"W" => {
                        ops.clear();
                        pts.clear();
                    }
                    b"K" => {
                        let (k, y, m, c) = (pop!(), pop!(), pop!(), pop!());
                        stroke = cmyk(c, m, y, k);
                    }
                    b"k" => {
                        let (k, y, m, c) = (pop!(), pop!(), pop!(), pop!());
                        fill = cmyk(c, m, y, k);
                    }
                    b"G" => stroke = Color { kind: 1, v: [pop!(), 0.0, 0.0, 0.0] },
                    b"g" => fill = Color { kind: 1, v: [pop!(), 0.0, 0.0, 0.0] },
                    b"XK" | b"XA" | b"Xk" | b"Xa" => {
                        let c = match stack.len() {
                            0..=2 => None,
                            3 => Some(Color { kind: 3, v: [stack[0], stack[1], stack[2], 0.0] }),
                            _ => Some(cmyk(stack[0], stack[1], stack[2], stack[3])),
                        };
                        if let Some(c) = c {
                            if op[1] == b'K' || op[1] == b'A' {
                                stroke = c;
                            } else {
                                fill = c;
                            }
                        }
                    }
                    b"scale" => {
                        let (y, x) = (pop!(), pop!());
                        ctm = mat_mul(&[x, 0.0, 0.0, y, 0.0, 0.0], &ctm);
                    }
                    b"translate" => {
                        let (y, x) = (pop!(), pop!());
                        ctm = mat_mul(&[1.0, 0.0, 0.0, 1.0, x, y], &ctm);
                    }
                    b"ct" if last_arr.len() == 6 => {
                        let a = &last_arr;
                        ctm = mat_mul(&[a[0], a[1], a[2], a[3], a[4], a[5]], &ctm);
                    }
                    b"gsave" | b"pgsv" => gstack.push((ctm, stroke, fill, width, dash.clone(), phase)),
                    b"grestore" | b"pgrs" => {
                        if let Some(g) = gstack.pop() {
                            (ctm, stroke, fill, width, dash, phase) = g;
                        }
                    }
                    b"/Components" => want_comps = true,
                    b"cmyk" => {
                        let (k, y, m, c) = (pop!(), pop!(), pop!(), pop!());
                        stroke = cmyk(c, m, y, k);
                        fill = stroke;
                    }
                    b"rgb" => {
                        let (b, g, r) = (pop!(), pop!(), pop!());
                        stroke = Color { kind: 3, v: [r, g, b, 0.0] };
                        fill = stroke;
                    }
                    b"gry" => {
                        stroke = Color { kind: 1, v: [pop!(), 0.0, 0.0, 0.0] };
                        fill = stroke;
                    }
                    b"sep" | b"sc" if comps.len() == 4 || comps.len() == 3 => {
                        let t = stack.last().copied().unwrap_or(1.0);
                        stroke = if comps.len() == 4 {
                            cmyk(comps[0] * t, comps[1] * t, comps[2] * t, comps[3] * t)
                        } else {
                            Color { kind: 3, v: [1.0 - (1.0 - comps[0]) * t, 1.0 - (1.0 - comps[1]) * t, 1.0 - (1.0 - comps[2]) * t, 0.0] }
                        };
                        fill = stroke;
                    }
                    b"w" | b"lw" => width = pop!(),
                    b"d" | b"dsh" => {
                        phase = pop!();
                        dash = std::mem::take(&mut last_arr);
                        if dash.iter().all(|d| *d <= 0.0) {
                            dash.clear();
                        }
                    }
                    _ => {}
                }
                stack.clear();
                arr = None;
            }
        }
    }

    if page.paths.is_empty() {
        return Err("NOEPS".into());
    }
    Ok(page)
}

#[cfg(test)]
mod tests {
    #[test]
    fn cs_dialect() {
        let s = "%!PS-Adobe-3.1 EPSF-3.0\n%%HiResBoundingBox: 0 0 332.654 396.433\n%%EndPageSetup\n1  -1  scale 0 -396.433 translate\npgsv\n[1 0 0 1 0 0 ]ct\ngsave\nnp\ngsave\n0 0 mo\n0 396.433 li\n332.654 396.433 li\ncp\nclp\n1 lw\n0 lc\n0 lj\n10 ml\n[] 0 dsh\ntrue sadj\n.5 62.8622 mo\n.5 28.563 28.563 .5 62.8622 .5 cv\n269.791 .5 li\ncp\nfalse sop\n/0 \n<<\n/Name (CMYK x)\n/0 \n[/DeviceCMYK] /CSA add_res\n/Components [ 0 0 0 1 ] \n>>\n/CSD add_res\n1 /0 /CSD get_res sepcs\n1 sep\n@\ngrestore\ngrestore\npgrs\n%%PageTrailer\n";
        let p = super::load(s.as_bytes()).unwrap();
        assert_eq!(p.paths.len(), 1);
        let q = &p.paths[0];
        assert!((q.pts[1] - (396.433 - 62.8622)).abs() < 0.01, "{:?}", &q.pts);
        assert_eq!(q.stroke.unwrap().kind, 4);
    }
}
