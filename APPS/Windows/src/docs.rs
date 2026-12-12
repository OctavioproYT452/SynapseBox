//! Documentos (paridad con Android 1.12.0 y el editor web 2.31): texto, hojas de cálculo y presentaciones del servidor.
//! Necesita SynapseBox 2.30+ con LibreOffice instalado en el servidor. Se autoguarda cada 30 s.
use crate::api::{Api, DocInfo, Fail, OfficeStatus, R, SlideLayout, Theme};
use crate::docs_core::{self as core, Cache, Val};
use crate::gui::{ago, card, hero, note};
use eframe::egui::{self, Align, Color32, FontFamily, FontId, RichText};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

enum M { Status(R<OfficeStatus>), List(R<Vec<DocInfo>>), Opened(R<Value>), Created(R<String>), Saved(R<String>), Done(R<String>), Vers(R<Vec<(i64, i64)>>) }

const KINDS: [(&str, &str); 3] = [("text", "Documento de texto"), ("sheet", "Hoja de cálculo"), ("slides", "Presentación")];
const PALETTE: [[u8; 3]; 9] = [[0, 0, 0], [192, 0, 0], [237, 125, 49], [255, 217, 102], [33, 115, 70], [43, 87, 154], [112, 48, 160], [127, 127, 127], [255, 255, 255]];
const FUNCS: [&str; 22] = ["SUM", "AVERAGE", "MIN", "MAX", "COUNT", "COUNTA", "PRODUCT", "ROUND", "ABS", "SQRT", "INT", "MOD", "POWER", "IF", "AND", "OR", "NOT", "CONCAT", "LEN", "UPPER", "LOWER", "PI"];
const AUTOSAVE: Duration = Duration::from_secs(30);

pub fn kind_color(kind: &str) -> Color32 { match kind { "sheet" => Color32::from_rgb(0x21, 0x73, 0x46), "slides" => Color32::from_rgb(0xC4, 0x3E, 0x1C), _ => Color32::from_rgb(0x2B, 0x57, 0x9A) } }
fn hex(s: &str) -> Color32 { let t = s.trim_start_matches('#'); if t.len() == 6 { if let Ok(n) = u32::from_str_radix(t, 16) { return Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8) } } Color32::GRAY }
fn to_hex(c: [u8; 3]) -> String { format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]) }
fn c32(c: [u8; 3]) -> Color32 { Color32::from_rgb(c[0], c[1], c[2]) }

#[derive(Clone, Default, PartialEq)]
struct CellSt { b: bool, i: bool, u: bool, a: Option<char>, bg: Option<[u8; 3]>, fg: Option<[u8; 3]> }
impl CellSt { fn is_empty(&self) -> bool { *self == CellSt::default() } }
fn parse_rgb(s: &str) -> Option<[u8; 3]> { let t = s.trim_start_matches('#'); if t.len() != 6 { return None } let n = u32::from_str_radix(t, 16).ok()?; Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]) }

#[derive(Clone)] struct Sl { layout: String, title: String, body: String, body2: String }

#[derive(Clone)]
struct Sheet { rows: Vec<Vec<String>>, styles: HashMap<(usize, usize), CellSt> }

enum Act { Save, Back, Export(String), ExportServer(String), Versions, Duplicate }

struct Editor {
    id: String, kind: String, name: String, fmt: String, dirty: bool, saving: bool, last_save: Instant, status: String, tab: usize,
    // texto
    text: String, zoom: f32, preview: bool, complex: bool, find: Option<(String, String)>,
    // hoja
    sh: Sheet, a: (usize, usize), e: (usize, usize), fx: String, fx_focus: bool, undo: Vec<Sheet>, redo: Vec<Sheet>, dr: usize, dc: usize,
    // presentación
    theme: String, slides: Vec<Sl>, cur: usize, present: Option<usize>,
    // buscar y reemplazar en la hoja: (buscar, reemplazar, aviso)
    sfind: Option<(String, String, String)>,
}

pub struct Docs {
    tx: mpsc::Sender<M>, rx: mpsc::Receiver<M>, busy: bool, msg: Option<(bool, String)>,
    st: Option<OfficeStatus>, list: Vec<DocInfo>, loaded: bool, ed: Option<Editor>, new_name: String, imp: String, confirm_del: Option<String>,
    q: String, vers: Option<Vec<(i64, i64)>>, dup_after: bool,
}

fn fmsg(e: &Fail) -> String {
    match e { Fail::Auth => "La sesión ha caducado: vuelve a iniciar sesión.".into(), _ if crate::api::old_server(e) => "Tu servidor no tiene los documentos: necesita SynapseBox 2.30 o superior con LibreOffice.".into(), _ => e.to_string() }
}

impl Docs {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Docs { tx, rx, busy: false, msg: None, st: None, list: vec![], loaded: false, ed: None, new_name: String::new(), imp: String::new(), confirm_del: None, q: String::new(), vers: None, dup_after: false }
    }
    pub fn reset(&mut self) { self.loaded = false; self.msg = None; }
    fn go<T: Send + 'static>(&mut self, ctx: &egui::Context, srv: &str, tok: &str, work: impl FnOnce(Api) -> T + Send + 'static, wrap: impl FnOnce(T) -> M + Send + 'static) {
        self.busy = true; let (tx, c, a) = (self.tx.clone(), ctx.clone(), Api::new(srv, tok));
        std::thread::spawn(move || { let r = work(a); let _ = tx.send(wrap(r)); c.request_repaint(); });
    }
    fn poll(&mut self, ctx: &egui::Context, srv: &str, tok: &str) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                M::Status(Ok(s)) => { self.st = Some(s); }
                M::Status(Err(e)) => { self.busy = false; self.msg = Some((false, fmsg(&e))); }
                M::List(Ok(l)) => { self.busy = false; self.list = l; }
                M::List(Err(e)) => { self.busy = false; self.msg = Some((false, fmsg(&e))); }
                M::Created(Ok(id)) => { self.busy = false; self.open(ctx, srv, tok, &id); }
                M::Created(Err(e)) => { self.busy = false; self.msg = Some((false, fmsg(&e))); }
                M::Opened(Ok(d)) => { self.busy = false; self.ed = Some(Editor::from_json(&d)); }
                M::Opened(Err(e)) => { self.busy = false; self.msg = Some((false, fmsg(&e))); }
                M::Saved(r) => if let Some(ed) = self.ed.as_mut() {
                    ed.saving = false;
                    match r { Ok(n) => { ed.name = n; ed.dirty = false; ed.last_save = Instant::now(); ed.status = format!("Guardado · Documentos/{}.{}", ed.name, ed.fmt); } Err(e) => ed.status = format!("Error al guardar: {}", fmsg(&e)) }
                },
                M::Vers(Ok(v)) => { self.busy = false; if v.is_empty() { if let Some(ed) = self.ed.as_mut() { ed.status = "Aún no hay versiones anteriores".into(); } } else { self.vers = Some(v); } }
                M::Vers(Err(e)) => { self.busy = false; if let Some(ed) = self.ed.as_mut() { ed.status = format!("{} (¿servidor 2.32 o superior?)", fmsg(&e)); } }
                M::Done(r) => { self.busy = false; self.msg = Some(match r { Ok(t) => (true, t), Err(e) => (false, fmsg(&e)) }); self.loaded = self.ed.is_some(); }
            }
        }
        if self.dup_after && self.ed.as_ref().map_or(false, |e| !e.saving) {
            self.dup_after = false; let id = self.ed.as_ref().unwrap().id.clone();
            self.go(ctx, srv, tok, move |a| a.doc_duplicate(&id).map(|_| "Copia creada en tu lista de documentos".to_string()), M::Done);
        }
    }
    fn open(&mut self, ctx: &egui::Context, srv: &str, tok: &str, id: &str) { let id = id.to_string(); self.go(ctx, srv, tok, move |a| a.doc_get(&id), M::Opened); }
    fn save(&mut self, ctx: &egui::Context, srv: &str, tok: &str) {
        let Some(ed) = self.ed.as_mut() else { return };
        if ed.saving { return }
        ed.saving = true; ed.status = "Guardando…".into();
        let (id, content, name, fmt) = (ed.id.clone(), ed.content(), ed.name.clone(), ed.fmt.clone());
        let (tx, c, a) = (self.tx.clone(), ctx.clone(), Api::new(srv, tok));
        std::thread::spawn(move || { let r = a.doc_save(&id, &content, &name, &fmt); let _ = tx.send(M::Saved(r)); c.request_repaint(); });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, srv: &str, tok: &str) {
        self.poll(ctx, srv, tok);
        if self.ed.is_some() { return self.editor_ui(ui, ctx, srv, tok) }
        hero(ui, "Documentos", "Texto, hojas de cálculo y presentaciones en tu servidor");
        if !self.loaded && !self.busy {
            self.loaded = true; self.busy = true;
            let (tx, c, a) = (self.tx.clone(), ctx.clone(), Api::new(srv, tok));
            std::thread::spawn(move || {
                match a.office_status() {
                    Ok(st) => { let list = if st.available { a.docs() } else { Ok(vec![]) }; let _ = tx.send(M::Status(Ok(st))); let _ = tx.send(M::List(list)); }
                    Err(e) => { let _ = tx.send(M::Status(Err(e))); }
                }
                c.request_repaint();
            });
        }
        if let Some((ok, t)) = &self.msg { note(ui, if *ok { "ok" } else { "err" }, t); }
        let Some(st) = self.st.clone() else { if self.busy { ui.horizontal(|ui| { ui.spinner(); ui.label("Cargando…"); }); } return };
        if !st.available { note(ui, "err", "Este servidor no tiene LibreOffice instalado, así que los documentos no están disponibles."); return }
        card(ui, "Nuevo documento", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text("Nombre").desired_width(220.0));
                for (k, l) in KINDS {
                    if ui.button(RichText::new(l).color(kind_color(k))).clicked() {
                        let name = if self.new_name.trim().is_empty() { l.to_string() } else { self.new_name.trim().to_string() };
                        let k = k.to_string(); self.new_name.clear(); self.go(ctx, srv, tok, move |a| a.doc_create(&k, &name), M::Created);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.imp).hint_text("Abrir archivo existente: ruta en tu carpeta (docx, odt, rtf, txt, html, xlsx, ods, csv)").desired_width(460.0));
                if ui.button("Abrir").clicked() && !self.imp.trim().is_empty() { let p = self.imp.trim().to_string(); self.imp.clear(); self.go(ctx, srv, tok, move |a| a.doc_import(&p), M::Created); }
            });
        });
        let k = self.q.trim().to_lowercase(); let list: Vec<DocInfo> = self.list.iter().filter(|d| k.is_empty() || d.name.to_lowercase().contains(&k)).cloned().collect();
        let (mut open, mut del, mut dup): (Option<String>, Option<String>, Option<String>) = (None, None, None);
        card(ui, &format!("Tus documentos ({})", list.len()), |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.q).hint_text("Buscar documento").desired_width(300.0));
            if list.is_empty() { ui.label(if self.list.is_empty() { "Aún no tienes documentos." } else { "Sin resultados." }); }
            for d in &list {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&d.name).strong().color(kind_color(&d.kind)));
                    ui.weak(format!("{} · .{} · {}", KINDS.iter().find(|k| k.0 == d.kind).map(|k| k.1).unwrap_or(""), d.fmt, ago(d.updated)));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| { if ui.small_button("Eliminar").clicked() { del = Some(d.id.clone()); } if ui.small_button("Duplicar").clicked() { dup = Some(d.id.clone()); } if ui.small_button("Abrir").clicked() { open = Some(d.id.clone()); } });
                });
            }
        });
        if let Some(id) = open { self.open(ctx, srv, tok, &id); }
        if let Some(id) = del { self.confirm_del = Some(id); }
        if let Some(id) = dup { self.go(ctx, srv, tok, move |a| a.doc_duplicate(&id).map(|_| "Copia creada".to_string()), M::Done); }
        if let Some(id) = self.confirm_del.clone() {
            let mut close = false;
            egui::Window::new("Eliminar documento").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label("Se borrará el documento y su archivo en Documentos.");
                ui.horizontal(|ui| {
                    if ui.button("Eliminar").clicked() { let i = id.clone(); self.go(ctx, srv, tok, move |a| a.doc_delete(&i).map(|_| "Documento eliminado".to_string()), M::Done); close = true; }
                    if ui.button("Cancelar").clicked() { close = true; }
                });
            });
            if close { self.confirm_del = None; }
        }
    }

    fn editor_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, srv: &str, tok: &str) {
        let (act, accent) = { let ed = self.ed.as_mut().unwrap(); let c = kind_color(&ed.kind); let st = self.st.clone().unwrap_or_default(); (ed.ui(ui, ctx, &st), c) };
        let _ = accent;
        // autoguardado cada 30 s
        let due = { let ed = self.ed.as_ref().unwrap(); ed.dirty && !ed.saving && ed.last_save.elapsed() >= AUTOSAVE };
        ctx.request_repaint_after(Duration::from_secs(1));
        match act {
            Some(Act::Save) => self.save(ctx, srv, tok),
            Some(Act::Back) => { if self.ed.as_ref().map_or(false, |e| e.dirty) { self.save(ctx, srv, tok); } self.ed = None; self.loaded = false; }
            Some(Act::Export(f)) => {
                let ed = self.ed.as_ref().unwrap(); let (id, name) = (ed.id.clone(), ed.name.clone());
                if let Some(p) = rfd::FileDialog::new().set_file_name(format!("{}.{}", name, f)).save_file() { self.go(ctx, srv, tok, move |a| a.doc_export(&id, &f, &p).map(|_| format!("Guardado en {}", p.display())), M::Done); }
            }
            Some(Act::ExportServer(f)) => { let id = self.ed.as_ref().unwrap().id.clone(); self.go(ctx, srv, tok, move |a| a.doc_save_as(&id, &f).map(|p| format!("Copia guardada en {}", p)), M::Done); }
            Some(Act::Versions) => { let id = self.ed.as_ref().unwrap().id.clone(); self.go(ctx, srv, tok, move |a| a.doc_versions(&id), M::Vers); }
            Some(Act::Duplicate) => { if self.ed.as_ref().map_or(false, |e| e.dirty) { self.save(ctx, srv, tok); } self.dup_after = true; }
            None => if due { self.save(ctx, srv, tok); }
        }
        if let Some(v) = self.vers.clone() {
            let (mut close, mut pick): (bool, Option<i64>) = (false, None);
            egui::Window::new("Restaurar versión").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.weak("Se guarda tu versión actual en el historial y se vuelve a la elegida.");
                for (ts, size) in &v { if ui.button(format!("{} · {} KB", ago(*ts), size / 1024 + 1)).clicked() { pick = Some(*ts); } }
                if ui.button("Cerrar").clicked() { close = true; }
            });
            if let Some(ts) = pick { let id = self.ed.as_ref().unwrap().id.clone(); if let Some(e) = self.ed.as_mut() { e.dirty = false; } self.vers = None;
                self.go(ctx, srv, tok, move |a| -> R<Value> { a.doc_restore(&id, ts)?; a.doc_get(&id) }, M::Opened); }
            else if close { self.vers = None; }
        }
    }
}

impl Editor {
    fn from_json(d: &Value) -> Editor {
        let kind = d["kind"].as_str().unwrap_or("text").to_string(); let c = &d["content"];
        let mut e = Editor { id: d["id"].as_str().unwrap_or("").into(), kind: kind.clone(), name: d["name"].as_str().unwrap_or("").into(), fmt: d["fmt"].as_str().unwrap_or("docx").into(), dirty: false, saving: false, last_save: Instant::now(),
            status: "Listo · se guarda solo cada 30 s".into(), tab: 0, text: String::new(), zoom: 1.0, preview: true, complex: false, find: None,
            sh: Sheet { rows: vec![], styles: HashMap::new() }, a: (0, 0), e: (0, 0), fx: String::new(), fx_focus: false, undo: vec![], redo: vec![], dr: 20, dc: 8,
            theme: "clasico".into(), slides: vec![], cur: 0, present: None, sfind: None };
        match kind.as_str() {
            "sheet" => {
                e.sh.rows = c["rows"].as_array().map(|a| a.iter().map(|r| r.as_array().map(|x| x.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default()).collect()).unwrap_or_default();
                let w = e.sh.rows.iter().map(|r| r.len()).max().unwrap_or(0).max(8); for r in e.sh.rows.iter_mut() { r.resize(w, String::new()); } if e.sh.rows.is_empty() { e.sh.rows = vec![vec![String::new(); 26]; 60]; }
                if let Some(o) = c["styles"].as_object() { for (k, v) in o { let mut p = k.split(','); if let (Some(r), Some(cc)) = (p.next().and_then(|x| x.parse().ok()), p.next().and_then(|x| x.parse().ok())) {
                    e.sh.styles.insert((r, cc), CellSt { b: v["b"].as_i64() == Some(1), i: v["i"].as_i64() == Some(1), u: v["u"].as_i64() == Some(1), a: v["a"].as_str().and_then(|s| s.chars().next()), bg: v["bg"].as_str().and_then(parse_rgb), fg: v["fg"].as_str().and_then(parse_rgb) }); } } }
                if let Some(b) = c["bold"].as_array() { for k in b.iter().filter_map(|x| x.as_str()) { let mut p = k.split(','); if let (Some(r), Some(cc)) = (p.next().and_then(|x| x.parse().ok()), p.next().and_then(|x| x.parse().ok())) { e.sh.styles.entry((r, cc)).or_default().b = true; } } }
                let (mut lr, mut lc) = (0, 0); for (r, row) in e.sh.rows.iter().enumerate() { for (cc, v) in row.iter().enumerate() { if !v.is_empty() { lr = lr.max(r); lc = lc.max(cc); } } }
                e.dr = (lr + 15).max(20).min(e.sh.rows.len()); e.dc = (lc + 3).max(8).min(w.max(8));
            }
            "slides" => {
                e.theme = c["theme"].as_str().filter(|s| !s.is_empty()).unwrap_or("clasico").into();
                e.slides = c["slides"].as_array().map(|a| a.iter().enumerate().map(|(i, o)| Sl { layout: o["layout"].as_str().unwrap_or(if i == 0 { "title" } else { "content" }).into(), title: o["title"].as_str().unwrap_or("").into(), body: o["body"].as_str().unwrap_or("").into(), body2: o["body2"].as_str().unwrap_or("").into() }).collect()).unwrap_or_default();
                if e.slides.is_empty() { e.slides.push(Sl { layout: "title".into(), title: String::new(), body: String::new(), body2: String::new() }); }
            }
            _ => { let h = c["html"].as_str().unwrap_or(""); e.complex = core::html_has_complex(h); e.text = core::html_to_markup(h); }
        }
        e
    }
    fn content(&self) -> Value {
        match self.kind.as_str() {
            "sheet" => { let mut st = serde_json::Map::new();
                for ((r, c), s) in &self.sh.styles { if s.is_empty() { continue } let mut o = serde_json::Map::new();
                    if s.b { o.insert("b".into(), json!(1)); } if s.i { o.insert("i".into(), json!(1)); } if s.u { o.insert("u".into(), json!(1)); }
                    if let Some(a) = s.a { o.insert("a".into(), json!(a.to_string())); } if let Some(b) = s.bg { o.insert("bg".into(), json!(to_hex(b))); } if let Some(f) = s.fg { o.insert("fg".into(), json!(to_hex(f))); }
                    st.insert(format!("{},{}", r, c), Value::Object(o)); }
                json!({"rows": self.sh.rows, "styles": st}) }
            "slides" => json!({"theme": self.theme, "slides": self.slides.iter().map(|s| json!({"layout": s.layout, "title": s.title, "body": s.body, "body2": s.body2})).collect::<Vec<_>>()}),
            _ => json!({"html": if self.text.is_empty() { "<p><br></p>".to_string() } else { core::markup_to_html(&self.text) }}),
        }
    }
    fn mark(&mut self) { self.dirty = true; self.status = "Cambios sin guardar".into(); }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, st: &OfficeStatus) -> Option<Act> {
        let col = kind_color(&self.kind); let mut act = None;
        // barra superior con el color del tipo
        egui::Frame::none().fill(col).inner_margin(egui::Margin::symmetric(10.0, 6.0)).rounding(8.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("← Documentos").clicked() { act = Some(Act::Back); }
                let r = ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(240.0)); if r.changed() { self.mark(); }
                let fmts = st.formats.get(&self.kind).cloned().unwrap_or_default();
                egui::ComboBox::from_id_salt("docfmt").selected_text(format!(".{}", self.fmt)).show_ui(ui, |ui| { for f in &fmts { if ui.selectable_value(&mut self.fmt, f.clone(), format!(".{}", f)).changed() { self.dirty = true; } } });
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.menu_button("Exportar", |ui| {
                        ui.label(RichText::new("Descargar como…").weak());
                        for f in &fmts { if ui.button(f.to_uppercase()).clicked() { act = Some(Act::Export(f.clone())); ui.close_menu(); } }
                        ui.separator(); ui.label(RichText::new("Guardar copia en Documentos del servidor…").weak());
                        for f in &fmts { if ui.button(format!("{} (servidor)", f.to_uppercase())).clicked() { act = Some(Act::ExportServer(f.clone())); ui.close_menu(); } }
                    });
                    if ui.button("Guardar ahora").clicked() { act = Some(Act::Save); }
                    ui.menu_button("Más", |ui| { if ui.button("Historial de versiones").clicked() { act = Some(Act::Versions); ui.close_menu(); } if ui.button("Duplicar documento").clicked() { act = Some(Act::Duplicate); ui.close_menu(); } });
                });
            });
        });
        // pestañas de la cinta
        let tabs: &[&str] = match self.kind.as_str() { "sheet" => &["Inicio", "Fórmulas", "Datos"], "slides" => &["Inicio", "Diseño"], _ => &["Inicio", "Insertar", "Vista"] };
        ui.horizontal(|ui| { for (i, t) in tabs.iter().enumerate() { if ui.selectable_label(self.tab == i, RichText::new(*t).color(if self.tab == i { col } else { ui.visuals().text_color() })).clicked() { self.tab = i; } } });
        ui.separator();
        match self.kind.as_str() { "sheet" => self.sheet_ui(ui, ctx, col), "slides" => self.slides_ui(ui, ctx, st, col), _ => self.text_ui(ui, ctx) }
        // barra de estado
        ui.add_space(4.0);
        egui::Frame::none().fill(col).inner_margin(egui::Margin::symmetric(10.0, 3.0)).rounding(6.0).show(ui, |ui| { ui.set_width(ui.available_width()); ui.label(RichText::new(&self.status).color(Color32::WHITE).small()); });
        act
    }

    // ===================== TEXTO (estilo Word) =====================
    fn text_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let id = egui::Id::new("doc_text_edit");
        let mut action: Option<(&'static str, &'static str)> = None; // ("wrap"|"line"|"insert", marca)
        ui.horizontal_wrapped(|ui| match self.tab {
            0 => {
                for (t, m) in [("N", "**"), ("K", "*"), ("S", "__"), ("T", "~~")] { if ui.button(RichText::new(t).strong()).on_hover_text(match m { "**" => "Negrita", "*" => "Cursiva", "__" => "Subrayado", _ => "Tachado" }).clicked() { action = Some(("wrap", m)); } }
                ui.separator();
                for (t, m, h) in [("Normal", "", "Párrafo normal"), ("Título 1", "# ", ""), ("Título 2", "## ", ""), ("Título 3", "### ", ""), ("Cita", "> ", ""), ("• Lista", "- ", ""), ("1. Lista", "1. ", "")] { let _ = h; if ui.button(t).clicked() { action = Some(("line", m)); } }
                ui.separator();
                for (t, m) in [("⯇", "[l] "), ("≡", "[c] "), ("⯈", "[r] "), ("☰", "[j] ")] { if ui.button(t).on_hover_text("Alineación del párrafo").clicked() { action = Some(("line", m)); } }
            }
            1 => {
                for (t, s) in [("Línea", "\n――――――――――――――\n"), ("Fecha", ""), ("© ® ™", "© ® ™ "), ("€ £ ¥", "€ £ ¥ "), ("→ ← ↑ ↓", "→ ← ↑ ↓ "), ("• ✓ ★", "• ✓ ★ "), ("± × ÷ ≠ ≤ ≥", "± × ÷ ≠ ≤ ≥ ")] { if ui.button(t).clicked() { action = Some(("insert", if t == "Fecha" { "@date" } else { s })); } }
                ui.weak("Las tablas e imágenes se insertan desde el editor web.");
            }
            _ => {
                if ui.button("A−").clicked() { self.zoom = (self.zoom - 0.1).max(0.6); } if ui.button("A+").clicked() { self.zoom = (self.zoom + 0.1).min(2.0); }
                ui.checkbox(&mut self.preview, "Vista previa de página");
                if ui.button("🔍 Buscar y reemplazar").clicked() { self.find = Some((String::new(), String::new())); }
            }
        });
        if self.complex { ui.colored_label(Color32::from_rgb(200, 120, 0), "Este documento tiene tablas o imágenes: aquí no se pueden editar y se perderán si lo guardas desde esta app. Ábrelo en el editor web para conservarlas."); }
        // aplicar la acción de la barra sobre la selección actual
        if let Some((kind, m)) = action {
            let st = egui::text_edit::TextEditState::load(ctx, id);
            let (a, b) = st.as_ref().and_then(|s| s.cursor.char_range()).map(|r| { let (x, y) = (r.primary.index, r.secondary.index); (x.min(y), x.max(y)) }).unwrap_or((self.text.chars().count(), self.text.chars().count()));
            let mut ch: Vec<char> = self.text.chars().collect(); let (a, b) = (a.min(ch.len()), b.min(ch.len())); #[allow(unused_assignments)] let mut sel = (a, b);
            match kind {
                "wrap" => { let ml = m.chars().count(); let mc: Vec<char> = m.chars().collect(); let mut ins = ch[..a].to_vec(); ins.extend(&mc); ins.extend(&ch[a..b]); ins.extend(&mc); ins.extend(&ch[b..]); ch = ins; sel = (a + ml, b + ml); }
                "line" => {
                    let ls = ch[..a].iter().rposition(|c| *c == '\n').map(|p| p + 1).unwrap_or(0); let le = ch[ls..].iter().position(|c| *c == '\n').map(|p| ls + p).unwrap_or(ch.len());
                    let mut line: String = ch[ls..le].iter().collect();
                    let is_align = matches!(m, "[l] " | "[c] " | "[r] " | "[j] ");
                    let al: String = ["[c] ", "[r] ", "[j] "].iter().find(|p| line.starts_with(**p)).map(|p| p.to_string()).unwrap_or_default();
                    let mut body = line[al.len()..].to_string();
                    if is_align { line = if m == "[l] " { body } else { format!("{}{}", m, body) }; }
                    else {
                        for p in ["### ", "## ", "# ", "> ", "- "] { if let Some(r) = body.strip_prefix(p) { body = r.to_string(); break; } }
                        let d = body.chars().take_while(|c| c.is_ascii_digit()).count(); if d > 0 && body[d..].starts_with(". ") { body = body[d + 2..].to_string(); }
                        line = format!("{}{}{}", al, m, body);
                    }
                    let nl: Vec<char> = line.chars().collect(); let nn = nl.len(); let mut o = ch[..ls].to_vec(); o.extend(nl); o.extend(&ch[le..]); ch = o; sel = (ls + nn, ls + nn);
                }
                _ => { let s = if m == "@date" { crate::timefmt::datetime(crate::config::now_ms()).split(' ').next().unwrap_or("").to_string() } else { m.to_string() }; let sc: Vec<char> = s.chars().collect(); let n = sc.len(); let mut o = ch[..a].to_vec(); o.extend(sc); o.extend(&ch[b..]); ch = o; sel = (a + n, a + n); }
            }
            self.text = ch.into_iter().collect(); self.mark();
            let mut s = st.unwrap_or_default(); s.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(sel.0), egui::text::CCursor::new(sel.1)))); s.store(ctx, id);
            ctx.memory_mut(|m| m.request_focus(id));
        }
        ui.horizontal_top(|ui| {
            let w = if self.preview { (ui.available_width() - 12.0) / 2.0 } else { ui.available_width() };
            ui.vertical(|ui| {
                ui.set_width(w);
                egui::ScrollArea::vertical().id_salt("txt_edit").max_height(ui.available_height().max(420.0) - 30.0).show(ui, |ui| {
                    let r = ui.add(egui::TextEdit::multiline(&mut self.text).id(id).desired_width(f32::INFINITY).desired_rows(24).font(FontId::new(14.0 * self.zoom, FontFamily::Proportional)).hint_text("Escribe aquí. Usa **negrita**, *cursiva*, __subrayado__, # Título, - viñetas…"));
                    if r.changed() { self.mark(); }
                });
            });
            if self.preview {
                ui.vertical(|ui| {
                    ui.set_width(w);
                    egui::ScrollArea::vertical().id_salt("txt_prev").max_height(ui.available_height().max(420.0) - 30.0).show(ui, |ui| {
                        egui::Frame::none().fill(Color32::WHITE).inner_margin(egui::Margin::symmetric(28.0, 24.0)).shadow(egui::epaint::Shadow { offset: [0.0, 2.0].into(), blur: 10.0, spread: 0.0, color: Color32::from_black_alpha(90) }).show(ui, |ui| {
                            ui.set_width(ui.available_width()); ui.set_min_height(380.0); render_markup(ui, &self.text, self.zoom);
                        });
                    });
                });
            }
        });
        let words = self.text.split_whitespace().count(); if !self.dirty { self.status = format!("{} palabras · {} caracteres", words, self.text.chars().count()); }
        // buscar y reemplazar
        if let Some((f, r)) = self.find.clone() {
            let (mut f, mut r) = (f, r); let mut close = false; let mut doit = false;
            egui::Window::new("Buscar y reemplazar").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.add(egui::TextEdit::singleline(&mut f).hint_text("Buscar")); ui.add(egui::TextEdit::singleline(&mut r).hint_text("Reemplazar por"));
                ui.horizontal(|ui| { if ui.button("Reemplazar todo").clicked() { doit = true; } if ui.button("Cerrar").clicked() { close = true; } });
            });
            if doit && !f.is_empty() { let n = self.text.matches(&f).count(); self.text = self.text.replace(&f, &r); if n > 0 { self.mark(); } self.status = format!("{} reemplazos", n); }
            self.find = if close { None } else { Some((f, r)) };
        }
    }

    // ===================== HOJA DE CÁLCULO (estilo Excel) =====================
    fn snap(&mut self) { self.undo.push(self.sh.clone()); if self.undo.len() > 60 { self.undo.remove(0); } self.redo.clear(); }
    fn rng(&self) -> (usize, usize, usize, usize) { (self.a.0.min(self.e.0), self.a.1.min(self.e.1), self.a.0.max(self.e.0), self.a.1.max(self.e.1)) }
    fn fmt_cells(&mut self, f: impl Fn(&mut CellSt)) {
        self.snap(); let (r1, c1, r2, c2) = self.rng();
        for r in r1..=r2 { for c in c1..=c2 { let mut s = self.sh.styles.get(&(r, c)).cloned().unwrap_or_default(); f(&mut s); if s.is_empty() { self.sh.styles.remove(&(r, c)); } else { self.sh.styles.insert((r, c), s); } } }
        self.mark();
    }
    fn tog(&mut self, p: char) { let (r, c, _, _) = self.rng(); let cur = self.sh.styles.get(&(r, c)).cloned().unwrap_or_default(); let on = !match p { 'b' => cur.b, 'i' => cur.i, _ => cur.u }; self.fmt_cells(move |s| match p { 'b' => s.b = on, 'i' => s.i = on, _ => s.u = on }); }
    fn select_cell(&mut self, r: usize, c: usize, extend: bool) { let r = r.min(self.sh.rows.len() - 1); let c = c.min(self.sh.rows[0].len() - 1); if extend { self.e = (r, c); } else { self.a = (r, c); self.e = (r, c); self.fx = self.sh.rows[r][c].clone(); } }
    fn remap(&mut self, f: impl Fn(usize, usize) -> Option<(usize, usize)>) { let old = std::mem::take(&mut self.sh.styles); for ((r, c), s) in old { if let Some(n) = f(r, c) { self.sh.styles.insert(n, s); } } }
    fn sort(&mut self, dir: i32) {
        self.snap(); let k = self.a.1; let ix: Vec<usize> = (0..self.sh.rows.len()).filter(|i| !self.sh.rows[*i][k].is_empty()).collect();
        let mut cache = Cache::new(); let vals: Vec<Val> = ix.iter().map(|i| core::value(&self.sh.rows, *i, k, &mut cache, 0)).collect();
        let mut order: Vec<usize> = (0..ix.len()).collect();
        order.sort_by(|a, b| { let o = match (&vals[*a], &vals[*b]) { (Val::Num(x), Val::Num(y)) => x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal), (x, y) => x.show().cmp(&y.show()) }; if dir < 0 { o.reverse() } else { o } });
        let w = self.sh.rows[0].len(); let data: Vec<(Vec<String>, Vec<Option<CellSt>>)> = ix.iter().map(|i| (self.sh.rows[*i].clone(), (0..w).map(|j| self.sh.styles.get(&(*i, j)).cloned()).collect())).collect();
        for (n, dst) in ix.iter().enumerate() { let d = &data[order[n]]; self.sh.rows[*dst] = d.0.clone(); for (j, s) in d.1.iter().enumerate() { match s { Some(s) => { self.sh.styles.insert((*dst, j), s.clone()); } None => { self.sh.styles.remove(&(*dst, j)); } } } }
        self.mark();
    }
    fn sheet_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, col: Color32) {
        let w = self.sh.rows[0].len();
        ui.horizontal_wrapped(|ui| match self.tab {
            0 => {
                if ui.button("↶").on_hover_text("Deshacer").clicked() { if let Some(s) = self.undo.pop() { self.redo.push(self.sh.clone()); self.sh = s; self.mark(); } }
                if ui.button("↷").on_hover_text("Rehacer").clicked() { if let Some(s) = self.redo.pop() { self.undo.push(self.sh.clone()); self.sh = s; self.mark(); } }
                ui.separator();
                if ui.button(RichText::new("N").strong()).clicked() { self.tog('b'); } if ui.button(RichText::new("K").italics()).clicked() { self.tog('i'); } if ui.button(RichText::new("S").underline()).clicked() { self.tog('u'); }
                for (t, a) in [("⯇", 'l'), ("≡", 'c'), ("⯈", 'r')] { if ui.button(t).clicked() { self.fmt_cells(move |s| s.a = Some(a)); } }
                ui.separator(); ui.label("Texto:");
                for p in PALETTE { if ui.add(egui::Button::new("  ").fill(c32(p)).min_size(egui::vec2(18.0, 18.0))).clicked() { self.fmt_cells(move |s| s.fg = Some(p)); } }
                ui.label("Relleno:");
                for p in PALETTE { if ui.add(egui::Button::new("  ").fill(c32(p)).min_size(egui::vec2(18.0, 18.0))).clicked() { self.fmt_cells(move |s| s.bg = Some(p)); } }
                ui.separator();
                if ui.button("+ Fila").clicked() { self.snap(); let a = self.a.0; self.sh.rows.insert(a, vec![String::new(); w]); core::fix_rows(&mut self.sh.rows, &move |r, c| Some((if r >= a { r + 1 } else { r }, c))); self.remap(move |r, c| Some((if r >= a { r + 1 } else { r }, c))); self.dr = (self.dr + 1).min(self.sh.rows.len()); self.mark(); }
                if ui.button("+ Columna").clicked() { self.snap(); let a = self.a.1; for r in self.sh.rows.iter_mut() { r.insert(a, String::new()); } core::fix_rows(&mut self.sh.rows, &move |r, c| Some((r, if c >= a { c + 1 } else { c }))); self.remap(move |r, c| Some((r, if c >= a { c + 1 } else { c }))); self.dc = (self.dc + 1).min(w + 1); self.mark(); }
                if ui.button("− Fila").clicked() && self.sh.rows.len() > 1 { self.snap(); let a = self.a.0; self.sh.rows.remove(a); core::fix_rows(&mut self.sh.rows, &move |r, c| if r == a { None } else { Some((if r > a { r - 1 } else { r }, c)) }); self.remap(move |r, c| if r == a { None } else { Some((if r > a { r - 1 } else { r }, c)) }); self.dr = self.dr.min(self.sh.rows.len()); self.select_cell(a, self.a.1, false); self.mark(); }
                if ui.button("− Columna").clicked() && w > 1 { self.snap(); let a = self.a.1; for r in self.sh.rows.iter_mut() { r.remove(a); } core::fix_rows(&mut self.sh.rows, &move |r, c| if c == a { None } else { Some((r, if c > a { c - 1 } else { c })) }); self.remap(move |r, c| if c == a { None } else { Some((r, if c > a { c - 1 } else { c })) }); self.dc = self.dc.min(w - 1); self.select_cell(self.a.0, a, false); self.mark(); }
                if ui.button("Borrar").clicked() { self.snap(); let (r1, c1, r2, c2) = self.rng(); for r in r1..=r2 { for c in c1..=c2 { self.sh.rows[r][c].clear(); self.sh.styles.remove(&(r, c)); } } self.fx.clear(); self.mark(); }
                if ui.button("Quitar formato").clicked() { self.snap(); let (r1, c1, r2, c2) = self.rng(); for r in r1..=r2 { for c in c1..=c2 { self.sh.styles.remove(&(r, c)); } } self.mark(); }
            }
            1 => {
                if ui.button("Σ Autosuma").clicked() {
                    self.snap(); let (r1, c1, r2, c2) = self.rng(); let mut cache = Cache::new();
                    if r1 == r2 && c1 == c2 { let mut r = self.a.0 as i64 - 1; while r >= 0 && core::value(&self.sh.rows, r as usize, self.a.1, &mut cache, 0).is_num() { r -= 1; }
                        if r != self.a.0 as i64 - 1 { let f = format!("=SUM({}{}:{}{})", core::col_name(c1), r + 2, core::col_name(c1), self.a.0); self.sh.rows[self.a.0][self.a.1] = f.clone(); self.fx = f; self.mark(); } else { self.status = "No hay números encima para sumar".into(); } }
                    else { let rr = if r2 + 1 < self.sh.rows.len() { r2 + 1 } else { r2 }; let f = format!("=SUM({}{}:{}{})", core::col_name(c1), r1 + 1, core::col_name(c2), r2 + 1); self.sh.rows[rr][c1] = f.clone(); self.a = (rr, c1); self.e = self.a; self.fx = f; self.dr = self.dr.max(rr + 1); self.mark(); }
                }
                egui::ComboBox::from_id_salt("fnc").selected_text("ƒx Insertar función").show_ui(ui, |ui| { for f in FUNCS { if ui.selectable_label(false, f).clicked() { self.fx = format!("={}(", f); self.fx_focus = true; } } });
            }
            _ => {
                if ui.button("Ordenar A→Z").clicked() { self.sort(1); } if ui.button("Ordenar Z→A").clicked() { self.sort(-1); }
                ui.separator();
                if ui.button("↓ Rellenar abajo").on_hover_text("Copia la primera fila del rango; las fórmulas ajustan sus referencias").clicked() { let (r1, c1, r2, c2) = self.rng(); if r2 > r1 { self.snap(); core::fill(&mut self.sh.rows, r1, c1, r2, c2, true); self.mark(); } else { self.status = "Selecciona un rango de varias filas".into(); } }
                if ui.button("→ Rellenar derecha").clicked() { let (r1, c1, r2, c2) = self.rng(); if c2 > c1 { self.snap(); core::fill(&mut self.sh.rows, r1, c1, r2, c2, false); self.mark(); } else { self.status = "Selecciona un rango de varias columnas".into(); } }
                if ui.button("Serie ↓").on_hover_text("Serie numérica con el paso de las dos primeras celdas").clicked() { let (r1, c1, r2, c2) = self.rng(); if r2 > r1 { self.snap(); core::series(&mut self.sh.rows, r1, c1, r2, c2); self.mark(); } else { self.status = "Selecciona un rango de varias filas".into(); } }
                if ui.button("Buscar…").clicked() { self.sfind = Some((String::new(), String::new(), String::new())); }
            }
        });
        if let Some((mut q, mut rp, mut info)) = self.sfind.take() {
            let (mut keep, mut next, mut repl) = (true, false, false);
            egui::Window::new("Buscar en la hoja").collapsible(false).resizable(false).show(ctx, |ui| {
                ui.add(egui::TextEdit::singleline(&mut q).hint_text("Buscar"));
                ui.add(egui::TextEdit::singleline(&mut rp).hint_text("Reemplazar por (opcional)"));
                ui.horizontal(|ui| { if ui.button("Siguiente").clicked() { next = true; } if ui.button("Reemplazar todo").clicked() { repl = true; } if ui.button("Cerrar").clicked() { keep = false; } });
                if !info.is_empty() { ui.weak(info.clone()); }
            });
            if next { match core::find(&self.sh.rows, &q, self.a) { Some((r, c)) => { info.clear(); self.select_cell(r, c, false); } None => info = "No se encontró".into() } }
            if repl { self.snap(); let n = core::replace_all(&mut self.sh.rows, &q, &rp); if n == 0 { self.undo.pop(); info = "No se encontró".into(); } else { info = format!("{} celdas cambiadas", n); let (r, c) = self.a; self.fx = self.sh.rows[r][c].clone(); self.mark(); } }
            if keep { self.sfind = Some((q, rp, info)); }
        }
        // barra de fórmulas
        let mut commit_move: Option<(i32, i32)> = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}{}", core::col_name(self.a.1), self.a.0 + 1)).strong()); ui.label("ƒx");
            let r = ui.add(egui::TextEdit::singleline(&mut self.fx).id(egui::Id::new("fxbar")).desired_width(ui.available_width()).hint_text("Valor o fórmula, por ejemplo =SUM(A1:A5)"));
            if self.fx_focus { r.request_focus(); self.fx_focus = false; if let Some(mut s) = egui::text_edit::TextEditState::load(ctx, r.id) { let n = self.fx.chars().count(); s.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(n), egui::text::CCursor::new(n)))); s.store(ctx, r.id); } }
            if r.changed() { let (ar, ac) = self.a; if self.sh.rows[ar][ac] != self.fx { self.snap(); self.sh.rows[ar][ac] = self.fx.clone(); self.mark(); } }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { commit_move = Some((1, 0)); }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Tab)) { commit_move = Some((0, 1)); }
        });
        if let Some((dr, dc)) = commit_move { self.select_cell((self.a.0 as i32 + dr).max(0) as usize, (self.a.1 as i32 + dc).max(0) as usize, false); }
        // teclado cuando ninguna caja de texto tiene el foco
        if ctx.memory(|m| m.focused()).is_none() {
            let shift = ui.input(|i| i.modifiers.shift); let ctl = ui.input(|i| i.modifiers.command);
            let evs = ui.input(|i| i.events.clone());
            for ev in evs { match ev {
                egui::Event::Key { key, pressed: true, modifiers, .. } => {
                    let (r, c) = if shift { self.e } else { self.a };
                    match key {
                        egui::Key::ArrowDown | egui::Key::Enter => { self.select_cell(r + 1, c, shift && key != egui::Key::Enter); } egui::Key::ArrowUp => { self.select_cell(r.saturating_sub(1), c, shift); }
                        egui::Key::ArrowRight | egui::Key::Tab => { self.select_cell(r, c + 1, shift); } egui::Key::ArrowLeft => { self.select_cell(r, c.saturating_sub(1), shift); }
                        egui::Key::F2 => { self.fx_focus = true; }
                        egui::Key::Delete | egui::Key::Backspace => { self.snap(); let (r1, c1, r2, c2) = self.rng(); for r in r1..=r2 { for c in c1..=c2 { self.sh.rows[r][c].clear(); } } self.fx.clear(); self.mark(); }
                        egui::Key::B if modifiers.command => self.tog('b'), egui::Key::I if modifiers.command => self.tog('i'), egui::Key::U if modifiers.command => self.tog('u'),
                        egui::Key::Z if modifiers.command => { if let Some(s) = self.undo.pop() { self.redo.push(self.sh.clone()); self.sh = s; self.mark(); } }
                        egui::Key::Y if modifiers.command => { if let Some(s) = self.redo.pop() { self.undo.push(self.sh.clone()); self.sh = s; self.mark(); } }
                        _ => {}
                    }
                }
                egui::Event::Text(t) if !ctl && !t.chars().all(|c| c.is_control()) => { self.snap(); self.fx = t.clone(); self.sh.rows[self.a.0][self.a.1] = t; self.fx_focus = true; self.mark(); }
                egui::Event::Copy => { let (r1, c1, r2, c2) = self.rng(); let mut cache = Cache::new(); let t: Vec<String> = (r1..=r2).map(|r| (c1..=c2).map(|c| core::value(&self.sh.rows, r, c, &mut cache, 0).show()).collect::<Vec<_>>().join("\t")).collect(); ctx.copy_text(t.join("\n")); }
                egui::Event::Paste(t) => { self.snap(); for (i, l) in t.replace('\r', "").trim_end_matches('\n').split('\n').enumerate() { for (j, v) in l.split('\t').enumerate() { let (r, c) = (self.a.0 + i, self.a.1 + j); if r < self.sh.rows.len() && c < self.sh.rows[0].len() { self.sh.rows[r][c] = v.to_string(); } } } self.fx = self.sh.rows[self.a.0][self.a.1].clone(); self.mark(); }
                _ => {} } }
        }
        // cuadrícula virtualizada por filas: solo se dibujan las visibles
        let (cw, rh) = (92.0, 22.0); let shift = ui.input(|i| i.modifiers.shift);
        let rows_n = self.dr.min(self.sh.rows.len()); let cols_n = self.dc.min(w); let mut cache = Cache::new(); let (r1, c1, r2, c2) = self.rng(); let mut click: Option<(usize, usize)> = None; let mut dbl = false;
        egui::ScrollArea::both().id_salt("sheet_grid").max_height(ui.available_height().max(300.0) - 70.0).auto_shrink([false, false]).show_rows(ui, rh, rows_n + 1, |ui, range| {
            ui.spacing_mut().item_spacing = egui::vec2(1.0, 1.0);
            for ri in range {
                ui.horizontal(|ui| {
                    if ri == 0 {
                        ui.add_sized([34.0, rh], egui::Label::new(""));
                        for c in 0..cols_n { let on = c >= c1 && c <= c2; ui.add_sized([cw, rh], egui::Label::new(RichText::new(core::col_name(c)).color(Color32::WHITE).background_color(if on { col } else { col.gamma_multiply(0.7) }).strong())); }
                    } else {
                        let r = ri - 1;
                        ui.add_sized([34.0, rh], egui::Label::new(RichText::new(format!("{}", r + 1)).weak()));
                        for c in 0..cols_n {
                            let v = core::value(&self.sh.rows, r, c, &mut cache, 0); let s = self.sh.styles.get(&(r, c)).cloned().unwrap_or_default();
                            let txt = if self.sh.rows[r][c].is_empty() { String::new() } else { v.show() };
                            let mut rt = RichText::new(txt); if s.b { rt = rt.strong(); } if s.i { rt = rt.italics(); } if s.u { rt = rt.underline(); } if let Some(f) = s.fg { rt = rt.color(c32(f)); }
                            let sel = r >= r1 && r <= r2 && c >= c1 && c <= c2; let active = (r, c) == self.a;
                            let fill = if let Some(b) = s.bg { c32(b) } else if sel { col.gamma_multiply(0.25) } else { ui.visuals().extreme_bg_color };
                            let al = s.a.unwrap_or(if v.is_num() { 'r' } else { 'l' });
                            let btn = egui::Button::new(rt).fill(fill).stroke(if active { egui::Stroke::new(2.0_f32, col) } else { egui::Stroke::new(0.5_f32, Color32::from_gray(110)) }).rounding(0.0).min_size(egui::vec2(cw, rh));
                            let resp = ui.add_sized([cw, rh], btn);
                            let _ = al;
                            if resp.clicked() { click = Some((r, c)); } if resp.double_clicked() { dbl = true; }
                        }
                    }
                });
            }
            ui.horizontal(|ui| { if ui.small_button("Mostrar más filas").clicked() { self.dr = (self.dr + 10).min(self.sh.rows.len()); } if ui.small_button("Más columnas").clicked() { self.dc = (self.dc + 4).min(w); } });
        });
        if let Some((r, c)) = click { self.select_cell(r, c, shift); if dbl { self.fx_focus = true; } }
        // estadísticas de la selección
        let (r1, c1, r2, c2) = self.rng(); let mut cache = Cache::new(); let mut n = vec![];
        for r in r1..=r2 { for c in c1..=c2 { if let Val::Num(x) = core::value(&self.sh.rows, r, c, &mut cache, 0) { n.push(x); } } }
        if !self.dirty { self.status = if r1 == r2 && c1 == c2 { format!("{}{} · listo", core::col_name(self.a.1), self.a.0 + 1) } else { let s: f64 = n.iter().sum(); format!("Promedio: {}   Recuento: {}   Suma: {}", Val::Num(if n.is_empty() { 0.0 } else { s / n.len() as f64 }).show(), n.len(), Val::Num(s).show()) }; }
    }

    // ===================== PRESENTACIÓN (estilo PowerPoint) =====================
    fn slides_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, st: &OfficeStatus, col: Color32) {
        let th = st.themes.iter().find(|t| t.id == self.theme).or(st.themes.first()).cloned().unwrap_or_default();
        if let Some(from) = self.present { return self.present_ui(ctx, st, &th, from) }
        ui.horizontal_wrapped(|ui| match self.tab {
            0 => {
                egui::ComboBox::from_id_salt("newlay").selected_text("＋ Nueva diapositiva").show_ui(ui, |ui| { for l in &st.layouts { if ui.selectable_label(false, &l.name).clicked() { self.slides.insert(self.cur + 1, Sl { layout: l.key.clone(), title: String::new(), body: String::new(), body2: String::new() }); self.cur += 1; self.mark(); } } });
                if ui.button("⧉ Duplicar").clicked() { let s = self.slides[self.cur].clone(); self.slides.insert(self.cur + 1, s); self.cur += 1; self.mark(); }
                if ui.button("🗑 Eliminar").clicked() && self.slides.len() > 1 { self.slides.remove(self.cur); self.cur = self.cur.saturating_sub(1); self.mark(); }
                if ui.button("↑").clicked() && self.cur > 0 { self.slides.swap(self.cur, self.cur - 1); self.cur -= 1; self.mark(); }
                if ui.button("↓").clicked() && self.cur + 1 < self.slides.len() { self.slides.swap(self.cur, self.cur + 1); self.cur += 1; self.mark(); }
                let cl = self.slides[self.cur].layout.clone();
                egui::ComboBox::from_id_salt("curlay").selected_text(format!("Disposición: {}", st.layouts.iter().find(|l| l.key == cl).map(|l| l.name.as_str()).unwrap_or(""))).show_ui(ui, |ui| { for l in &st.layouts { if ui.selectable_label(cl == l.key, &l.name).clicked() { self.slides[self.cur].layout = l.key.clone(); self.mark(); } } });
                if ui.button("▶ Presentar").clicked() { self.present = Some(0); } if ui.button("▶ Desde esta").clicked() { self.present = Some(self.cur); }
            }
            _ => { for t in &st.themes { let b = egui::Button::new(RichText::new(format!("Aa  {}", t.name)).color(hex(&t.title))).fill(hex(&t.bg)).stroke(egui::Stroke::new(if t.id == self.theme { 2.5_f32 } else { 1.0_f32 }, hex(&t.accent))); if ui.add(b).clicked() { self.theme = t.id.clone(); self.mark(); } } }
        });
        let layouts = st.layouts.clone();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(168.0);
                egui::ScrollArea::vertical().id_salt("thumbs").max_height(ui.available_height().max(360.0) - 30.0).show(ui, |ui| {
                    for i in 0..self.slides.len() {
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(156.0, 156.0 * 15.75 / 28.0), egui::Sense::click());
                        paint_slide(&ui.painter_at(rect), rect, &self.slides[i], &th, &layouts);
                        if i == self.cur { ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(2.5_f32, col)); }
                        if resp.clicked() { self.cur = i; } ui.add_space(4.0);
                    }
                });
            });
            ui.vertical(|ui| {
                let w = ui.available_width().min(900.0); let (rect, _) = ui.allocate_exact_size(egui::vec2(w, w * 15.75 / 28.0), egui::Sense::hover());
                paint_slide(&ui.painter_at(rect), rect, &self.slides[self.cur], &th, &layouts);
                ui.add_space(6.0);
                let lay = layouts.iter().find(|l| l.key == self.slides[self.cur].layout).cloned().or(layouts.first().cloned()).unwrap_or_default(); let mut ch = false;
                let s = &mut self.slides[self.cur];
                ui.label("Título"); ch |= ui.add(egui::TextEdit::singleline(&mut s.title).desired_width(f32::INFINITY)).changed();
                if lay.b.is_some() { ui.label(if lay.c.is_some() { "Texto (columna izquierda, una línea por viñeta)" } else { "Texto (una línea por viñeta)" }); ch |= ui.add(egui::TextEdit::multiline(&mut s.body).desired_rows(4).desired_width(f32::INFINITY)).changed(); }
                if lay.c.is_some() { ui.label("Texto (columna derecha)"); ch |= ui.add(egui::TextEdit::multiline(&mut s.body2).desired_rows(4).desired_width(f32::INFINITY)).changed(); }
                if ch { self.mark(); }
            });
        });
        if !self.dirty { self.status = format!("Diapositiva {} de {} · diseño {}", self.cur + 1, self.slides.len(), th.name); }
    }
    fn present_ui(&mut self, ctx: &egui::Context, st: &OfficeStatus, th: &Theme, from: usize) {
        let mut k = from.min(self.slides.len() - 1); let mut end = false;
        ctx.input(|i| { if i.key_pressed(egui::Key::Escape) { end = true; }
            if i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::PageDown) || i.key_pressed(egui::Key::Enter) { if k + 1 < self.slides.len() { k += 1; } else { end = true; } }
            if i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::PageUp) { k = k.saturating_sub(1); } });
        egui::Area::new(egui::Id::new("present")).order(egui::Order::Foreground).fixed_pos(egui::pos2(0.0, 0.0)).show(ctx, |ui| {
            let sr = ctx.screen_rect(); let (rect, resp) = ui.allocate_exact_size(sr.size(), egui::Sense::click());
            ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
            let s = (sr.width() / 28.0).min(sr.height() / 15.75); let r = egui::Rect::from_center_size(rect.center(), egui::vec2(28.0 * s, 15.75 * s));
            paint_slide(&ui.painter_at(r), r, &self.slides[k], th, &st.layouts);
            ui.painter().text(rect.right_bottom() - egui::vec2(10.0, 8.0), egui::Align2::RIGHT_BOTTOM, format!("{}/{} · Esc para salir", k + 1, self.slides.len()), FontId::proportional(12.0), Color32::from_gray(120));
            if resp.clicked() { if k + 1 < self.slides.len() { k += 1; } else { end = true; } }
        });
        self.present = if end { None } else { Some(k) };
        ctx.request_repaint();
    }
}

/// Dibuja una diapositiva con la misma geometría (cm sobre 28 × 15,75) que usa el servidor al exportar.
fn paint_slide(p: &egui::Painter, rect: egui::Rect, s: &Sl, th: &Theme, layouts: &[SlideLayout]) {
    let u = rect.width() / 28.0; let l = layouts.iter().find(|l| l.key == s.layout).or(layouts.first()); let Some(l) = l else { return };
    p.rect_filled(rect, 0.0, if l.sec { hex(&th.accent) } else { hex(&th.bg) });
    let at = |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(rect.min + egui::vec2(x * u, y * u), egui::vec2(w * u, h * u));
    if !l.sec { let d = match th.deco.as_str() { "top" => Some((0.0, 0.0, 28.0, 0.6)), "left" => Some((0.0, 0.0, 0.7, 15.75)), "bottom" => Some((0.0, 15.1, 28.0, 0.65)), _ => None }; if let Some((x, y, w, h)) = d { p.rect_filled(at(x, y, w, h), 0.0, hex(&th.accent)); } }
    let fam = if th.font.contains("Courier") { FontFamily::Monospace } else { FontFamily::Proportional };
    let one = |g: &crate::api::Geo, text: &str, title: bool| {
        let color = if title { if l.sec { Color32::WHITE } else { hex(&th.title) } } else { hex(&th.text) };
        let shown = text.lines().filter(|x| !x.trim().is_empty()).map(|x| if g.bul { format!("• {}", x.trim_start_matches(|c| c == '-' || c == '•' || c == '*' || c == ' ')) } else { x.to_string() }).collect::<Vec<_>>().join("\n");
        if shown.is_empty() { return }
        let pad = 0.2 * u; let mut job = egui::text::LayoutJob::simple(shown, FontId::new(g.pt * 0.0352778 * u, fam.clone()), color, (g.w * u - 2.0 * pad).max(1.0));
        if g.center { job.halign = Align::Center; }
        let gal = p.layout_job(job); let b = at(g.x, g.y, g.w, g.h);
        let y = if title { b.top() + ((b.height() - gal.size().y) / 2.0).max(0.0) } else { b.top() + pad };
        let pp = p.with_clip_rect(b.intersect(rect));
        pp.galley(egui::pos2(b.left() + pad, y), gal.clone(), color);
        if g.bold { pp.galley(egui::pos2(b.left() + pad + 0.5 * u * 0.05 + 0.4, y), gal, color); } // negrita simulada (las fuentes de la app no traen negrita)
    };
    one(&l.t, &s.title, true); if let Some(b) = &l.b { one(b, &s.body, false); } if let Some(c) = &l.c { one(c, &s.body2, false); }
}

/// Vista previa del texto con marcas (las fuentes integradas no traen negrita: se resalta con color más intenso).
fn render_markup(ui: &mut egui::Ui, text: &str, zoom: f32) {
    use egui::text::{LayoutJob, TextFormat};
    for line in text.split('\n') {
        let mut l = line; let mut al = Align::Min;
        for (m, a) in [("[c] ", Align::Center), ("[r] ", Align::Max), ("[j] ", Align::Min), ("[l] ", Align::Min)] { if let Some(r) = l.strip_prefix(m) { l = r; al = a; } }
        let (mut size, mut strong, mut it, mut pre) = (14.0 * zoom, false, false, String::new());
        if let Some(r) = l.strip_prefix("### ") { l = r; size = 16.0 * zoom; strong = true; } else if let Some(r) = l.strip_prefix("## ") { l = r; size = 19.0 * zoom; strong = true; } else if let Some(r) = l.strip_prefix("# ") { l = r; size = 24.0 * zoom; strong = true; }
        else if let Some(r) = l.strip_prefix("> ") { l = r; it = true; pre = "▍ ".into(); } else if let Some(r) = l.strip_prefix("- ") { l = r; pre = "•  ".into(); }
        if l.is_empty() && pre.is_empty() { ui.add_space(size * 0.8); continue }
        let base = if strong { Color32::from_rgb(0x1F, 0x37, 0x63) } else { Color32::from_gray(0x33) };
        let mut job = LayoutJob::default(); job.wrap.max_width = ui.available_width(); job.halign = al;
        let fmt = |b: bool, i: bool, u: bool, s: bool| TextFormat { font_id: FontId::proportional(size), color: if b || strong { if strong { base } else { Color32::BLACK } } else { base }, italics: i || it, underline: if u { egui::Stroke::new(1.0_f32, base) } else { egui::Stroke::NONE }, strikethrough: if s { egui::Stroke::new(1.0_f32, base) } else { egui::Stroke::NONE }, ..Default::default() };
        if !pre.is_empty() { job.append(&pre, 0.0, fmt(false, false, false, false)); }
        let c: Vec<char> = l.chars().collect(); let (mut b, mut i, mut u, mut s) = (false, false, false, false); let mut buf = String::new(); let mut k = 0;
        let at = |k: usize, m: &str| m.chars().enumerate().all(|(j, ch)| c.get(k + j) == Some(&ch));
        while k < c.len() {
            let tok = if at(k, "**") { Some(("**", 2)) } else if at(k, "__") { Some(("__", 2)) } else if at(k, "~~") { Some(("~~", 2)) } else if c[k] == '*' { Some(("*", 1)) } else { None };
            if let Some((t, n)) = tok { if !buf.is_empty() { job.append(&buf, 0.0, fmt(b, i, u, s)); buf.clear(); } match t { "**" => b = !b, "__" => u = !u, "~~" => s = !s, _ => i = !i } k += n; } else { buf.push(c[k]); k += 1; }
        }
        if !buf.is_empty() { job.append(&buf, 0.0, fmt(b, i, u, s)); }
        ui.with_layout(egui::Layout::top_down(if al == Align::Min { Align::Min } else { al }), |ui| { ui.label(job); });
    }
}
