#![windows_subsystem = "windows"]

mod eps;
mod i18n;
mod model;
mod update;
use i18n::Lang;

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use model::{Color, Page, OP_C, OP_L, OP_M, OP_Z, PT_TO_MM};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

fn log(msg: &str) {
    use std::io::Write;
    let path = std::env::temp_dir().join("ai-lite.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{msg}");
    }
}

fn main() -> eframe::Result {
    log("main: start");
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--update") {
        let log = args.get(1).cloned().unwrap_or_default();
        let r = match update::check() {
            Some(tag) => format!("new {tag}: {:?}", update::apply()),
            None => "no update".to_string(),
        };
        let _ = std::fs::write(log, r);
        return Ok(());
    }
    if args.first().map(String::as_str) == Some("--scan") {
        scan(&args[1..]);
        return Ok(());
    }
    if args.first().map(String::as_str) == Some("--cli") {
        cli(&args[1..]);
        return Ok(());
    }
    std::panic::set_hook(Box::new(|info| {
        log(&format!("panic: {info}"));
        error_box(&info.to_string());
    }));
    let mut opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    opts.wgpu_options.wgpu_setup = eframe::egui_wgpu::WgpuSetup::CreateNew(
        eframe::egui_wgpu::WgpuSetupCreateNew {
            native_adapter_selector: Some(std::sync::Arc::new(|adapters, surface| {
                use eframe::wgpu::DeviceType;
                for a in adapters {
                    let i = a.get_info();
                    log(&format!("adapter: {} {:?} {:?}", i.name, i.backend, i.device_type));
                }
                adapters
                    .iter()
                    .filter(|a| surface.is_none_or(|s| a.is_surface_supported(s)))
                    .min_by_key(|a| {
                        let i = a.get_info();
                        let backend = match i.backend {
                            eframe::wgpu::Backend::Dx12 => 0,
                            eframe::wgpu::Backend::Gl => 1,
                            _ => 2,
                        };
                        let kind = match i.device_type {
                            DeviceType::DiscreteGpu => 0,
                            DeviceType::IntegratedGpu => 1,
                            DeviceType::VirtualGpu => 2,
                            DeviceType::Cpu => 3,
                            DeviceType::Other => 4,
                        };
                        (kind >= 3, backend, kind)
                    })
                    .inspect(|a| {
                        let i = a.get_info();
                        log(&format!("selected: {} {:?}", i.name, i.backend));
                    })
                    .cloned()
                    .ok_or_else(|| "no usable graphics adapter".to_string())
            })),
            ..eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle()
        },
    );
    log("main: run_native");
    let r = eframe::run_native(
        "AI Lite",
        opts,
        Box::new(move |cc| {
            log("main: window created");
            setup_fonts(&cc.egui_ctx);
            update::cleanup();
            let mut app = App::default();
            app.start_update_check();
            if let Some(p) = args.first() {
                app.open(PathBuf::from(p));
            }
            Ok(Box::new(app))
        }),
    );
    log(&format!("main: run_native returned {:?}", r.as_ref().err().map(|e| e.to_string())));
    if let Err(e) = &r {
        error_box(&e.to_string());
    }
    r
}

fn error_box(msg: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("AI Lite")
        .set_description(msg)
        .show();
}

fn scan(a: &[String]) {
    use std::io::Write;
    let (Some(list), Some(out)) = (a.first(), a.get(1)) else { return };
    let list = std::fs::read_to_string(list).unwrap_or_default();
    let mut f = std::fs::File::create(out).unwrap();
    for line in list.lines() {
        let path = line.split('\t').next_back().unwrap_or("");
        if path.is_empty() {
            continue;
        }
        let t = std::time::Instant::now();
        let res = std::panic::catch_unwind(|| std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| model::load(&b)));
        let ms = t.elapsed().as_millis();
        let row = match res {
            Err(_) => format!("PANIC\t-\t-\t-\t-\t{ms}"),
            Ok(Err(e)) => format!("ERR:{e}\t-\t-\t-\t-\t{ms}"),
            Ok(Ok(p)) => {
                let est: f32 = p.paths.iter().filter(|q| q.stroke.is_some()).map(|q| q.est).sum();
                format!("OK\t{}\t{}\t{}\t{}\t{ms}\t{:.0}", p.paths.len(), p.labels.len(), p.texts, p.images, est)
            }
        };
        let _ = writeln!(f, "{row}\t{path}");
        let _ = f.flush();
    }
}

fn cli(a: &[String]) {
    let (Some(inp), Some(out)) = (a.first(), a.get(1)) else { return };
    let mut log = String::new();
    let t = std::time::Instant::now();
    let page = model::load(&std::fs::read(inp).unwrap()).unwrap();
    let mut alive = vec![true; page.paths.len()];
    log += &format!("paths={} texts={} images={} load={:?}\n", page.paths.len(), page.texts, page.images, t.elapsed());
    for i in model::duplicates(&page, &alive) {
        alive[i as usize] = false;
    }
    log += &format!("after dedup={}\n", alive.iter().filter(|a| **a).count());
    if let Some(min) = a.get(2).and_then(|s| s.parse::<f32>().ok()) {
        for (i, p) in page.paths.iter().enumerate() {
            if p.len * PT_TO_MM < min {
                alive[i] = false;
            }
        }
        log += &format!("after min_len={}\n", alive.iter().filter(|a| **a).count());
    }
    let n = model::save(&page, &alive, true, std::path::Path::new(out)).unwrap();
    log += &format!("written={n}\n");
    let (mut l, mut c) = (0, 0);
    for (i, p) in page.paths.iter().enumerate() {
        if alive[i] && p.stroke.is_some() {
            l += p.ops.iter().filter(|o| **o == OP_L || **o == OP_Z).count();
            c += p.ops.iter().filter(|o| **o == OP_C).count();
        }
    }
    let est: f32 = page.paths.iter().zip(&alive).filter(|(p, a)| **a && p.stroke.is_some()).map(|(p, _)| p.est).sum();
    log += &format!("lines={l} curves={c} est={est:.0} labels={}\n", page.labels.len());
    for t in page.labels.iter().take(12) {
        log += &format!("  [{:.1},{:.1}] size={:.1} ang={:.2} {}\n", t.x, t.y, t.size, t.angle, t.text);
    }
    std::fs::write(format!("{out}.txt"), log).unwrap();
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for file in ["C:/Windows/Fonts/meiryo.ttc", "C:/Windows/Fonts/YuGothR.ttc", "C:/Windows/Fonts/msgothic.ttc"] {
        if let Ok(b) = std::fs::read(file) {
            fonts.font_data.insert("jp".into(), Arc::new(egui::FontData::from_owned(b)));
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.get_mut(&fam).unwrap().push("jp".into());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
}

struct ColorStat {
    color: Color,
    count: usize,
}

struct App {
    page: Option<Page>,
    alive: Vec<bool>,
    sel: Vec<bool>,
    sel_n: usize,
    undo: Vec<Vec<u32>>,
    file_name: String,
    rx: Option<Receiver<Result<(Page, String), String>>>,
    msg: String,
    zoom: f32,
    pan: Vec2,
    fit_pending: bool,
    strokes_only: bool,
    min_len_mm: f32,
    max_width_pt: f32,
    colors: Vec<ColorStat>,
    stats_dirty: bool,
    drag_start: Option<Pos2>,
    frame_ms: f32,
    lang: Lang,
    about: bool,
    help: bool,
    show_text: bool,
    new_version: Option<String>,
    upd_check: Option<Receiver<Option<String>>>,
    upd_apply: Option<Receiver<Result<(), String>>>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            page: None,
            alive: Vec::new(),
            sel: Vec::new(),
            sel_n: 0,
            undo: Vec::new(),
            file_name: String::new(),
            rx: None,
            msg: String::new(),
            zoom: 1.0,
            pan: Vec2::ZERO,
            fit_pending: false,
            strokes_only: true,
            min_len_mm: 1.0,
            max_width_pt: 0.0,
            colors: Vec::new(),
            stats_dirty: false,
            drag_start: None,
            frame_ms: 0.0,
            lang: Lang::load(),
            about: false,
            help: false,
            show_text: true,
            new_version: None,
            upd_check: None,
            upd_apply: None,
        }
    }
}

fn c32(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

impl App {
    fn open(&mut self, path: PathBuf) {
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.msg = self.lang.t("opening").into();
        std::thread::spawn(move || {
            let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let r = std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| model::load(&b))
                .map(|p| (p, name));
            let _ = tx.send(r);
        });
    }

    fn start_update_check(&mut self) {
        let (tx, rx) = channel();
        self.upd_check = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(update::check());
        });
    }

    fn start_update_apply(&mut self) {
        let (tx, rx) = channel();
        self.upd_apply = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(update::apply());
        });
    }

    fn alive_count(&self) -> usize {
        self.alive.iter().filter(|a| **a).count()
    }

    fn save_count(&self) -> usize {
        let Some(page) = &self.page else { return 0 };
        page.paths
            .iter()
            .zip(&self.alive)
            .filter(|(p, a)| **a && (!self.strokes_only || p.stroke.is_some()))
            .count()
    }

    fn seg_count(&self) -> usize {
        let Some(page) = &self.page else { return 0 };
        (page.paths
            .iter()
            .zip(&self.alive)
            .filter(|(p, a)| **a && (!self.strokes_only || p.stroke.is_some()))
            .map(|(p, _)| p.est)
            .sum::<f32>() * 1.15) as usize
    }

    fn delete(&mut self, idx: Vec<u32>) {
        if idx.is_empty() {
            return;
        }
        for &i in &idx {
            self.alive[i as usize] = false;
            if self.sel[i as usize] {
                self.sel[i as usize] = false;
                self.sel_n -= 1;
            }
        }
        self.msg = self.lang.f("deleted", &[idx.len().to_string()]);
        self.undo.push(idx);
        self.stats_dirty = true;
    }

    fn undo(&mut self) {
        if let Some(idx) = self.undo.pop() {
            for i in &idx {
                self.alive[*i as usize] = true;
            }
            self.msg = self.lang.f("undone", &[idx.len().to_string()]);
            self.stats_dirty = true;
        }
    }

    fn selected(&self) -> Vec<u32> {
        (0..self.sel.len() as u32).filter(|i| self.sel[*i as usize]).collect()
    }

    fn clear_sel(&mut self) {
        self.sel.iter_mut().for_each(|s| *s = false);
        self.sel_n = 0;
    }

    fn matching(&self, f: impl Fn(&model::VPath) -> bool) -> Vec<u32> {
        let Some(page) = &self.page else { return vec![] };
        page.paths
            .iter()
            .enumerate()
            .filter(|(i, p)| self.alive[*i] && f(p))
            .map(|(i, _)| i as u32)
            .collect()
    }

    fn refresh_stats(&mut self) {
        self.stats_dirty = false;
        let mut m: BTreeMap<u64, ColorStat> = BTreeMap::new();
        if let Some(page) = &self.page {
            for (i, p) in page.paths.iter().enumerate() {
                if !self.alive[i] {
                    continue;
                }
                if let Some(c) = p.stroke {
                    m.entry(c.key()).or_insert(ColorStat { color: c, count: 0 }).count += 1;
                }
            }
        }
        self.colors = m.into_values().collect();
        self.colors.sort_by(|a, b| b.count.cmp(&a.count));
    }

    fn fit(&mut self, size: Vec2) {
        let Some(page) = &self.page else { return };
        let m = page.media;
        let (w, h) = (m[2] - m[0], m[3] - m[1]);
        self.zoom = (size.x / w).min(size.y / h) * 0.95;
        self.pan = Vec2::new((size.x - w * self.zoom) / 2.0, (size.y - h * self.zoom) / 2.0);
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let Some(page) = &self.page else {
            ui.label(lang.t("no_file"));
            return;
        };
        ui.label(lang.f("page", &[format!("{:.0}", (page.media[2] - page.media[0]) * PT_TO_MM), format!("{:.0}", (page.media[3] - page.media[1]) * PT_TO_MM)]));
        ui.label(lang.f("total", &[page.paths.len().to_string()]));
        ui.label(lang.f("remain", &[self.alive_count().to_string()]));
        ui.label(lang.f("will_save", &[self.save_count().to_string()]));
        let segs = self.seg_count();
        let col = if segs > 100_000 {
            Color32::from_rgb(200, 0, 0)
        } else if segs > 70_000 {
            Color32::from_rgb(200, 120, 0)
        } else {
            Color32::from_rgb(0, 140, 0)
        };
        ui.colored_label(col, lang.f("entity", &[segs.to_string()]));
        if !page.labels.is_empty() {
            ui.checkbox(&mut self.show_text, lang.f("show_text", &[page.labels.len().to_string()]));
            ui.colored_label(Color32::from_rgb(200, 120, 0), lang.t("text_note"));
        }
        if page.images > 0 {
            ui.colored_label(Color32::from_rgb(200, 120, 0), lang.f("skipped", &[page.images.to_string()]));
        }
        ui.checkbox(&mut self.strokes_only, lang.t("strokes_only"));
        ui.separator();

        let mut to_delete: Option<Vec<u32>> = None;

        ui.strong(lang.t("by_color"));
        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
            for cs in &self.colors {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, c32(cs.color.rgb()));
                    ui.painter().rect_stroke(r, 2.0, Stroke::new(1.0, Color32::GRAY), egui::StrokeKind::Inside);
                    ui.label(format!("{}", cs.count));
                    if ui.small_button(lang.t("del")).clicked() {
                        let key = cs.color.key();
                        to_delete = Some(self.matching(|p| p.stroke.map(|c| c.key()) == Some(key)));
                    }
                });
            }
        });
        let fill_only = self.matching(|p| p.stroke.is_none());
        ui.horizontal(|ui| {
            ui.label(lang.f("fill_only", &[fill_only.len().to_string()]));
            if ui.small_button(lang.t("del")).clicked() {
                to_delete = Some(fill_only);
            }
        });
        ui.separator();

        ui.strong(lang.t("short_h"));
        ui.horizontal(|ui| {
            ui.label(lang.t("shorter"));
            ui.add(egui::DragValue::new(&mut self.min_len_mm).speed(0.05).range(0.0..=1000.0).suffix(" mm"));
        });
        let lim = self.min_len_mm / PT_TO_MM;
        let short = self.matching(|p| p.len < lim);
        if ui.button(lang.f("del_short", &[short.len().to_string()])).clicked() {
            to_delete = Some(short);
        }
        ui.separator();

        ui.strong(lang.t("thin_h"));
        ui.horizontal(|ui| {
            ui.label(lang.t("thinner"));
            ui.add(egui::DragValue::new(&mut self.max_width_pt).speed(0.01).range(0.0..=100.0).suffix(" pt"));
        });
        let mw = self.max_width_pt;
        let thin = self.matching(|p| p.stroke.is_some() && p.width < mw);
        if ui.button(lang.f("del_thin", &[thin.len().to_string()])).clicked() {
            to_delete = Some(thin);
        }
        ui.separator();

        if ui.button(lang.t("del_dup")).clicked() {
            to_delete = Some(model::duplicates(self.page.as_ref().unwrap(), &self.alive));
        }

        if let Some(idx) = to_delete {
            self.delete(idx);
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = resp.rect;
        painter.rect_filled(rect, 0.0, Color32::from_gray(90));
        if self.page.is_none() {
            return;
        }
        if self.fit_pending {
            self.fit_pending = false;
            self.fit(rect.size());
        }

        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                if let Some(mp) = ui.input(|i| i.pointer.hover_pos()) {
                    let f = (scroll * 0.002).exp();
                    let rel = mp - rect.min;
                    self.pan = rel - (rel - self.pan) * f;
                    self.zoom *= f;
                }
            }
        }
        if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
            self.pan += resp.drag_delta();
        }

        let page = self.page.as_ref().unwrap();
        let m = page.media;
        let (z, o) = (self.zoom, rect.min + self.pan);
        let to_screen = |x: f32, y: f32| Pos2::new(o.x + (x - m[0]) * z, o.y + (m[3] - y) * z);
        let to_page = |p: Pos2| ((p.x - o.x) / z + m[0], m[3] - (p.y - o.y) / z);

        painter.rect_filled(Rect::from_two_pos(to_screen(m[0], m[1]), to_screen(m[2], m[3])), 0.0, Color32::WHITE);

        let primary = egui::PointerButton::Primary;
        if resp.drag_started_by(primary) {
            self.drag_start = resp.interact_pointer_pos();
        }
        let (shift, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
        let mut pick: Option<(Rect, bool)> = None;
        if resp.drag_stopped_by(primary) {
            if let (Some(a), Some(b)) = (self.drag_start.take(), resp.interact_pointer_pos()) {
                pick = Some((Rect::from_two_pos(a, b), true));
            }
        } else if resp.clicked_by(primary) {
            if let Some(p) = resp.interact_pointer_pos() {
                pick = Some((Rect::from_center_size(p, Vec2::splat(8.0)), false));
            }
        }

        let t0 = std::time::Instant::now();
        let clip = rect.expand(2.0);
        let mut buf: Vec<Pos2> = Vec::new();
        let mut new_sel: Vec<(u32, f32)> = Vec::new();
        let sel_rect = pick.map(|(r, _)| r);
        let window = pick.map(|(_, w)| w).unwrap_or(false);
        let mut count_drawn = 0usize;

        for (i, p) in page.paths.iter().enumerate() {
            if !self.alive[i] {
                continue;
            }
            let a = to_screen(p.bbox[0], p.bbox[3]);
            let b = to_screen(p.bbox[2], p.bbox[1]);
            let bb = Rect::from_min_max(a, b);
            if let Some(sr) = sel_rect {
                if window {
                    if sr.contains_rect(bb) {
                        new_sel.push((i as u32, 0.0));
                    }
                } else if bb.expand(4.0).intersects(sr) {
                    let d = poly_dist(p, &to_screen, sr.center());
                    if d < 5.0 {
                        new_sel.push((i as u32, d));
                    }
                }
            }
            if !bb.intersects(clip) || (bb.width() < 0.5 && bb.height() < 0.5) {
                continue;
            }
            count_drawn += 1;
            let selected = self.sel[i];
            let (col, w) = if selected {
                (Color32::RED, 2.5)
            } else if let Some(c) = p.stroke {
                (c32(c.rgb()), (p.width * z).clamp(0.8, 3.0))
            } else if self.strokes_only {
                (Color32::from_rgb(230, 190, 190), 0.8)
            } else {
                (c32(p.fill.unwrap().rgb()), 0.8)
            };
            let stroke = Stroke::new(w, col);
            let small = bb.width().max(bb.height()) < 4.0;
            let mut k = 0;
            let flush = |buf: &mut Vec<Pos2>, painter: &egui::Painter| {
                if buf.len() >= 2 {
                    painter.add(Shape::line(std::mem::take(buf), stroke));
                } else {
                    buf.clear();
                }
            };
            for &op in &p.ops {
                match op {
                    OP_M => {
                        flush(&mut buf, &painter);
                        buf.push(to_screen(p.pts[k], p.pts[k + 1]));
                        k += 2;
                    }
                    OP_L => {
                        buf.push(to_screen(p.pts[k], p.pts[k + 1]));
                        k += 2;
                    }
                    OP_C => {
                        let e = to_screen(p.pts[k + 4], p.pts[k + 5]);
                        if small {
                            buf.push(e);
                        } else if let Some(&s) = buf.last() {
                            let c1 = to_screen(p.pts[k], p.pts[k + 1]);
                            let c2 = to_screen(p.pts[k + 2], p.pts[k + 3]);
                            for j in 1..=8 {
                                let t = j as f32 / 8.0;
                                let u = 1.0 - t;
                                let v = s.to_vec2() * (u * u * u)
                                    + c1.to_vec2() * (3.0 * u * u * t)
                                    + c2.to_vec2() * (3.0 * u * t * t)
                                    + e.to_vec2() * (t * t * t);
                                buf.push(v.to_pos2());
                            }
                        }
                        k += 6;
                    }
                    OP_Z => {
                        if let Some(&f) = buf.first() {
                            buf.push(f);
                        }
                    }
                    _ => {}
                }
            }
            flush(&mut buf, &painter);
        }
        if self.show_text {
            for t in &page.labels {
                let px = t.size * z;
                let pos = to_screen(t.x, t.y);
                if px < 3.0 || !clip.expand(px * 4.0).contains(pos) {
                    continue;
                }
                let col = c32(t.color.rgb());
                let galley = painter.layout_no_wrap(t.text.clone(), egui::FontId::proportional(px), col);
                let off = egui::emath::Rot2::from_angle(-t.angle) * Vec2::new(0.0, px * 0.9);
                painter.add(Shape::Text(egui::epaint::TextShape::new(pos - off, galley, col).with_angle(-t.angle)));
            }
        }
        self.frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
        let _ = count_drawn;

        let mut same_type: Option<Vec<u32>> = None;
        if let Some((_, false)) = pick {
            if let (Some(&(i, _)), false) = (new_sel.first(), ctrl) {
                let key = type_key(&page.paths[i as usize]);
                same_type = Some(
                    page.paths
                        .iter()
                        .enumerate()
                        .filter(|(j, q)| self.alive[*j] && type_key(q) == key)
                        .map(|(j, _)| j as u32)
                        .collect(),
                );
            }
        }
        if let Some((_, win)) = pick {
            if !shift {
                self.clear_sel();
            }
            if !win {
                new_sel.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
                new_sel.truncate(1);
            }
            if let Some(v) = same_type {
                self.msg = self.lang.f("picked", &[v.len().to_string()]);
                new_sel = v.into_iter().map(|i| (i, 0.0)).collect();
            }
            for (i, _) in new_sel {
                if !self.sel[i as usize] {
                    self.sel[i as usize] = true;
                    self.sel_n += 1;
                }
            }
        }

        if let (Some(a), Some(b)) = (self.drag_start, ui.input(|i| i.pointer.hover_pos())) {
            let r = Rect::from_two_pos(a, b);
            painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(40, 120, 255, 30));
            painter.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_rgb(40, 120, 255)), egui::StrokeKind::Inside);
        }
        let _ = to_page;
    }
}

fn type_key(p: &model::VPath) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    p.stroke.map(|c| c.key()).hash(&mut h);
    ((p.width * 100.0).round() as i32).hash(&mut h);
    for d in &p.dash {
        ((d * 100.0).round() as i32).hash(&mut h);
    }
    h.finish()
}

fn poly_dist(p: &model::VPath, to_screen: &impl Fn(f32, f32) -> Pos2, c: Pos2) -> f32 {
    let mut best = f32::MAX;
    let mut k = 0;
    let mut prev: Option<Pos2> = None;
    let mut first: Option<Pos2> = None;
    let mut seg = |a: Pos2, b: Pos2| {
        let ab = b - a;
        let l2 = ab.length_sq();
        let t = if l2 > 0.0 { ((c - a).dot(ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
        best = best.min((a + ab * t - c).length());
    };
    for &op in &p.ops {
        match op {
            OP_M => {
                let q = to_screen(p.pts[k], p.pts[k + 1]);
                prev = Some(q);
                first = Some(q);
                k += 2;
            }
            OP_L | OP_C => {
                let n = if op == OP_L { 2 } else { 6 };
                for j in (0..n).step_by(2) {
                    let q = to_screen(p.pts[k + j], p.pts[k + j + 1]);
                    if let Some(a) = prev {
                        seg(a, q);
                    }
                    prev = Some(q);
                }
                k += n;
            }
            _ => {
                if let (Some(a), Some(b)) = (prev, first) {
                    seg(a, b);
                }
            }
        }
    }
    best
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Ok((page, name))) => {
                    self.alive = vec![true; page.paths.len()];
                    self.sel = vec![false; page.paths.len()];
                    self.sel_n = 0;
                    self.undo.clear();
                    self.msg = self.lang.f("opened", &[name.clone(), page.paths.len().to_string()]);
                    self.file_name = name;
                    self.strokes_only = page.paths.iter().any(|p| p.stroke.is_some());
                    self.page = Some(page);
                    self.fit_pending = true;
                    self.stats_dirty = true;
                    self.rx = None;
                }
                Ok(Err(e)) => {
                    self.msg = if e == "NOEPS" { self.lang.t("err_nopdf").into() } else { e };
                    self.rx = None;
                }
                Err(_) => ctx.request_repaint(),
            }
        }
        if let Some(rx) = &self.upd_check {
            match rx.try_recv() {
                Ok(v) => {
                    self.new_version = v;
                    self.upd_check = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.upd_check = None,
                Err(_) => ctx.request_repaint_after(std::time::Duration::from_secs(1)),
            }
        }
        if let Some(rx) = &self.upd_apply {
            match rx.try_recv() {
                Ok(Ok(())) => std::process::exit(0),
                Ok(Err(e)) => {
                    self.msg = self.lang.f("upd_fail", &[e]);
                    self.upd_apply = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.upd_apply = None,
                Err(_) => ctx.request_repaint_after(std::time::Duration::from_millis(300)),
            }
        }
        if let Some(f) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| Some(f.path().to_path_buf()))) {
            self.open(f);
        }
        if self.stats_dirty {
            self.refresh_stats();
        }

        let (del, undo, esc, fit) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                i.modifiers.command && i.key_pressed(egui::Key::Z),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::F),
            )
        });
        if del && self.sel_n > 0 {
            let s = self.selected();
            self.delete(s);
        }
        if undo {
            self.undo();
        }
        if esc {
            self.clear_sel();
        }
        if fit {
            self.fit_pending = true;
        }

        let lang = self.lang;
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button(lang.t("open")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("PDF / AI / EPS", &["pdf", "ai", "eps"]).pick_file() {
                        self.open(p);
                    }
                }
                let has = self.page.is_some();
                if ui.add_enabled(has, egui::Button::new(lang.t("save"))).clicked() {
                    let stem = self.file_name.rsplit_once('.').map(|s| s.0).unwrap_or("out");
                    if let Some(p) = rfd::FileDialog::new()
                        .set_file_name(format!("{stem}_light.pdf"))
                        .add_filter("PDF", &["pdf"])
                        .save_file()
                    {
                        self.msg = match model::save(self.page.as_ref().unwrap(), &self.alive, self.strokes_only, &p) {
                            Ok(n) => {
                                let kb = std::fs::metadata(&p).map(|m| m.len() / 1024).unwrap_or(0);
                                lang.f("saved", &[n.to_string(), kb.to_string()])
                            }
                            Err(e) => e,
                        };
                    }
                }
                ui.separator();
                if ui.add_enabled(self.sel_n > 0, egui::Button::new(lang.f("del_sel", &[self.sel_n.to_string()]))).clicked() {
                    let s = self.selected();
                    self.delete(s);
                }
                if ui.add_enabled(self.sel_n > 0, egui::Button::new(lang.t("keep_sel"))).clicked() {
                    let keep = self.sel.clone();
                    let idx = self.matching(|_| true).into_iter().filter(|i| !keep[*i as usize]).collect();
                    self.delete(idx);
                }
                if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(lang.t("undo"))).clicked() {
                    self.undo();
                }
                if ui.add_enabled(has, egui::Button::new(lang.t("fit"))).clicked() {
                    self.fit_pending = true;
                }
                ui.separator();
                if ui.button(lang.t("help_btn")).clicked() {
                    self.help = true;
                }
                if ui.button(lang.t("tab_about")).clicked() {
                    self.about = true;
                }
                let cur = Lang::ALL.iter().find(|(l, _)| *l == self.lang).unwrap().1;
                egui::ComboBox::from_id_salt("lang").selected_text(cur).show_ui(ui, |ui| {
                    for (l, name) in Lang::ALL {
                        if ui.selectable_value(&mut self.lang, l, name).clicked() {
                            l.save();
                        }
                    }
                });
            });
        });
        if let Some(tag) = self.new_version.clone() {
            egui::Panel::top("update").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(Color32::from_rgb(40, 160, 80), lang.f("upd_avail", &[tag]));
                    if self.upd_apply.is_some() {
                        ui.label(lang.t("upd_busy"));
                    } else if ui.button(lang.t("upd_btn")).clicked() {
                        self.start_update_apply();
                    }
                });
            });
        }
        egui::Panel::bottom("bottom").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(if self.msg.is_empty() { lang.t("hint0") } else { &self.msg });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("{:.0}%  |  {}  |  {}", self.zoom * 100.0 * 72.0 / 96.0, lang.f("draw_ms", &[format!("{:.0}", self.frame_ms)]), lang.t("help")));
                });
            });
        });
        egui::Panel::left("side").exact_size(240.0).show(ui, |ui| self.side_panel(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.canvas(ui));
        if self.help {
            let mut close = false;
            let m = egui::Modal::new(egui::Id::new("help")).show(ui.ctx(), |ui| {
                ui.set_width(520.0);
                ui.heading(lang.t("help_btn"));
                ui.separator();
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for line in lang.t("help_body").lines() {
                        if let Some(h) = line.strip_prefix('■') {
                            ui.add_space(6.0);
                            ui.strong(h.trim());
                        } else if !line.is_empty() {
                            ui.label(line);
                        }
                    }
                });
                ui.separator();
                ui.vertical_centered(|ui| close = ui.button(lang.t("close")).clicked());
            });
            if close || m.should_close() {
                self.help = false;
            }
        }
        if self.about {
            let mut close = false;
            let m = egui::Modal::new(egui::Id::new("about")).show(ui.ctx(), |ui| {
                ui.set_width(320.0);
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    ui.heading("AI Lite");
                    ui.label(lang.t("about_desc"));
                    ui.add_space(12.0);
                    ui.label(format!("{}: {}", lang.t("version"), env!("CARGO_PKG_VERSION")));
                    ui.add_space(12.0);
                    ui.strong(lang.t("developer"));
                    ui.label("Okamoto Takashi");
                    ui.label("okatech0311@gmail.com");
                    ui.hyperlink("https://www.okadev.jp");
                    ui.add_space(12.0);
                    close = ui.button(lang.t("close")).clicked();
                });
            });
            if close || m.should_close() {
                self.about = false;
            }
        }
    }
}
