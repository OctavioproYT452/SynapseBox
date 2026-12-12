//! Documentos (paridad con Android 1.12.0, Windows 1.6.0 y el editor web 2.31): texto, hojas de cálculo y presentaciones.
//! Necesita SynapseBox 2.30+ con LibreOffice en el servidor. Autoguardado cada 30 s.
use super::*;
use crate::docs_core::{self as core, Cache};
use api::{DocInfo, Geo, OfficeStatus, SlideLayout, Theme, R};
use cairo::{Context, FontSlant, FontWeight};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const KINDS: [(&str, &str); 3] = [("text", "Documento de texto"), ("sheet", "Hoja de cálculo"), ("slides", "Presentación")];
const PALETTE: [&str; 12] = ["#000000", "#c00000", "#ed7d31", "#ffd966", "#217346", "#2b579a", "#7030a0", "#7f7f7f", "#ffffff", "#fff2cc", "#e2efda", "#deebf7"];
const FUNCS: [&str; 22] = ["SUM", "AVERAGE", "MIN", "MAX", "COUNT", "COUNTA", "PRODUCT", "ROUND", "ABS", "SQRT", "INT", "MOD", "POWER", "IF", "AND", "OR", "NOT", "CONCAT", "LEN", "UPPER", "LOWER", "PI"];
const CSS: &str = "
.kbadge { border-radius: 8px; padding: 3px 10px; font-weight: 700; color: white; }
.k-text { background-color: #2B579A; } .k-sheet { background-color: #217346; } .k-slides { background-color: #C43E1C; }
.ribbon { background-color: #181b26; border-bottom: 1px solid #2a2f3e; padding: 4px 8px; }
textview.docpage, textview.docpage text { background-color: #ffffff; color: #1b1b1b; }
textview.docpage { padding: 10px 18px; font-size: 12pt; }
.cell { background-color: #ffffff; color: #1b1b1b; border-right: 1px solid #d4d4d4; border-bottom: 1px solid #d4d4d4; padding: 1px 4px; }
.cin { background-color: #d9ead3; }
.csel { box-shadow: inset 0 0 0 2px #217346; }
.chead { background-color: #e6e6e6; color: #444444; font-weight: 700; padding: 1px 6px; border: 1px solid #c8c8c8; }
.xB { font-weight: 700; } .xI { font-style: italic; } .xU { text-decoration: underline; }
button.sw { min-width: 22px; min-height: 22px; padding: 0; border-radius: 4px; }
button.slidethumb { border: 2px solid transparent; border-radius: 6px; padding: 2px; }
button.slidethumb.active { border-color: #C43E1C; }
";
thread_local! { static DYN: (gtk::CssProvider, RefCell<HashSet<String>>) = {
    let p = gtk::CssProvider::new();
    if let Some(d) = gtk::gdk::Display::default() { gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1); }
    (p, RefCell::new(HashSet::new()))
}; }
/// Clase CSS para un color (se crea al vuelo): `xf…` texto, `xb…` fondo.
fn ccls(fg: bool, hex: &str) -> String {
    let h = hex.trim_start_matches('#').to_lowercase();
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) { return String::new() }
    let name = format!("{}{}", if fg { "xf" } else { "xb" }, h);
    DYN.with(|(p, set)| { let mut s = set.borrow_mut(); if s.insert(name.clone()) {
        let css: String = s.iter().map(|n| format!(".{} {{ {}: #{}; }}\n", n, if n.starts_with("xf") { "color" } else { "background-color" }, &n[2..])).collect(); p.load_from_data(&css); } });
    name
}
fn rgb(h: &str) -> (f64, f64, f64) {
    let t = h.trim_start_matches('#');
    if t.len() == 6 { if let Ok(n) = u32::from_str_radix(t, 16) { return (((n >> 16) & 255) as f64 / 255.0, ((n >> 8) & 255) as f64 / 255.0, (n & 255) as f64 / 255.0) } }
    (0.5, 0.5, 0.5)
}
fn tv_text(b: &gtk::TextBuffer) -> String { b.text(&b.start_iter(), &b.end_iter(), false).to_string() }
fn tb(label: &str, tip: &str, f: impl Fn() + 'static) -> gtk::Button { let b = btn(label, "flat"); b.set_tooltip_text(Some(tip)); b.connect_clicked(move |_| f()); b }
fn sep() -> gtk::Separator { gtk::Separator::new(gtk::Orientation::Vertical) }
fn ribbon() -> (gtk::Box, gtk::ScrolledWindow) {
    let r = hbox(2); r.add_css_class("ribbon");
    let sw = gtk::ScrolledWindow::builder().child(&r).vscrollbar_policy(gtk::PolicyType::Never).build(); (r, sw)
}
fn palette_btn(label: &str, fg: bool, f: impl Fn(Option<String>) + 'static) -> gtk::MenuButton {
    let pop = gtk::Popover::new(); let v = vbox(4); v.set_margin_top(6); v.set_margin_bottom(6); v.set_margin_start(6); v.set_margin_end(6);
    let f = Rc::new(f); let grid = gtk::Grid::new(); grid.set_row_spacing(4); grid.set_column_spacing(4);
    for (i, h) in PALETTE.iter().enumerate() {
        let b = gtk::Button::new(); b.add_css_class("sw"); b.add_css_class(&ccls(false, h)); let (f, p, h) = (f.clone(), pop.clone(), h.to_string());
        b.connect_clicked(move |_| { f(Some(h.clone())); p.popdown(); }); grid.attach(&b, (i % 6) as i32, (i / 6) as i32, 1, 1);
    }
    v.append(&grid); let none = btn("Sin color", "flat"); { let (f, p) = (f.clone(), pop.clone()); none.connect_clicked(move |_| { f(None); p.popdown(); }); } v.append(&none);
    pop.set_child(Some(&v)); let _ = fg;
    let mb = gtk::MenuButton::builder().label(label).popover(&pop).build(); mb.add_css_class("flat"); mb
}

// ---------------------------------------------------------------- estado común del editor
struct Ed { id: String, name: String, fmt: String, kind: String, dirty: bool, saving: bool, get: Option<Rc<dyn Fn() -> Value>> }
#[derive(Clone)]
struct Ctx { win: gtk::ApplicationWindow, ed: Rc<RefCell<Ed>>, status: gtk::Label, st: Rc<OfficeStatus>, alive: Rc<Cell<bool>> }
impl Ctx {
    fn mark(&self) { let mut e = self.ed.borrow_mut(); e.dirty = true; drop(e); self.status.set_label("Cambios sin guardar · se guardan solos cada 30 s"); }
    fn save(&self, then: Option<Rc<dyn Fn()>>) {
        let (id, name, fmt, content) = { let mut e = self.ed.borrow_mut();
            if e.saving { return } let Some(g) = e.get.clone() else { return };
            e.saving = true; e.dirty = false; (e.id.clone(), e.name.clone(), e.fmt.clone(), g()) };
        self.status.set_label("Guardando…");
        let (me, c) = (self.clone(), Config::load());
        bg(move || Api::new(&c.server, &c.token).doc_save(&id, &content, &name, &fmt), move |r| {
            let mut e = me.ed.borrow_mut(); e.saving = false;
            match r { Ok(n) => { e.name = n; let t = format!("Guardado · Documentos/{}.{}", e.name, e.fmt); drop(e); me.status.set_label(&t); }
                Err(err) => { e.dirty = true; drop(e); me.status.set_label(&format!("Error al guardar: {}", err)); } }
            if let Some(t) = then { t(); }
        });
    }
    fn export(&self, fmt: &str, server: bool) {
        let (id, name, ofmt, content) = { let e = self.ed.borrow(); (e.id.clone(), e.name.clone(), e.fmt.clone(), e.get.as_ref().map(|g| g())) };
        let Some(content) = content else { return };
        self.ed.borrow_mut().dirty = false; self.status.set_label("Exportando…");
        let (me, c, fmt) = (self.clone(), Config::load(), fmt.to_string());
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let dir = ["Descargas", "Downloads"].iter().map(|d| std::path::PathBuf::from(&home).join(d)).find(|p| p.is_dir()).unwrap_or_else(|| std::path::PathBuf::from(&home));
        let dest = dir.join(format!("{}.{}", name.replace('/', "_"), fmt));
        bg(move || -> R<String> { let a = Api::new(&c.server, &c.token); a.doc_save(&id, &content, &name, &ofmt)?;
            if server { a.doc_save_as(&id, &fmt).map(|p| format!("Copia en el servidor: {}", p)) } else { a.doc_export(&id, &fmt, &dest)?; Ok(format!("Descargado en {}", dest.display())) } },
            move |r| match r { Ok(t) => { me.status.set_label(&t); if let Some(p) = t.strip_prefix("Descargado en ") { if let Some(d) = std::path::Path::new(p).parent() { open(&d.to_string_lossy()); } } }
                Err(e) => me.status.set_label(&format!("Error: {}", e)) });
    }
}

// ---------------------------------------------------------------- texto
fn split_line(l: &str) -> (&str, &str, &str) { // (alineación, bloque, texto)
    let mut rest = l; let mut al = "";
    for m in ["[c] ", "[r] ", "[j] ", "[l] "] { if let Some(r) = rest.strip_prefix(m) { rest = r; al = m; break } }
    for m in ["### ", "## ", "# ", "> ", "- "] { if let Some(r) = rest.strip_prefix(m) { return (al, m, r) } }
    let d = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if d > 0 && rest[d..].starts_with(". ") { return (al, &rest[..d + 2], &rest[d + 2..]) }
    (al, "", rest)
}
fn toggle_line(l: &str, pre: &str, align: bool) -> String {
    let (al, bl, body) = split_line(l);
    if align { let na = if al == pre || pre == "[l] " { "" } else { pre }; format!("{}{}{}", na, bl, body) }
    else { let nb = if bl == pre { "" } else { pre }; format!("{}{}{}", al, nb, body) }
}
fn line_op(buf: &gtk::TextBuffer, pre: &str, align: bool) {
    let it = buf.iter_at_mark(&buf.get_insert()); let Some(mut s) = buf.iter_at_line(it.line()) else { return };
    let mut e = s.clone(); if !e.ends_line() { e.forward_to_line_end(); }
    let new = toggle_line(buf.text(&s, &e, false).as_str(), pre, align);
    buf.delete(&mut s, &mut e); buf.insert(&mut s, &new);
}
fn wrap_sel(buf: &gtk::TextBuffer, l: &str, r: &str) {
    let (so, eo) = match buf.selection_bounds() { Some((s, e)) => (s.offset(), e.offset()), None => { let o = buf.iter_at_mark(&buf.get_insert()).offset(); (o, o) } };
    let mut it = buf.iter_at_offset(eo); buf.insert(&mut it, r); let mut it = buf.iter_at_offset(so); buf.insert(&mut it, l);
    if so == eo { let p = buf.iter_at_offset(so + l.chars().count() as i32); buf.place_cursor(&p); }
}
fn make_tags(b: &gtk::TextBuffer) {
    use gtk::pango::{Style, Underline};
    let _ = b.create_tag(Some("h1"), &[("scale", &1.9f64), ("weight", &700i32)]); let _ = b.create_tag(Some("h2"), &[("scale", &1.5f64), ("weight", &700i32)]); let _ = b.create_tag(Some("h3"), &[("scale", &1.25f64), ("weight", &700i32)]);
    let _ = b.create_tag(Some("b"), &[("weight", &700i32)]); let _ = b.create_tag(Some("i"), &[("style", &Style::Italic)]); let _ = b.create_tag(Some("u"), &[("underline", &Underline::Single)]);
    let _ = b.create_tag(Some("s"), &[("strikethrough", &true)]); let _ = b.create_tag(Some("q"), &[("left-margin", &24i32), ("foreground", &"#666666"), ("style", &Style::Italic)]);
    let _ = b.create_tag(Some("li"), &[("left-margin", &18i32)]);
    let _ = b.create_tag(Some("c"), &[("justification", &gtk::Justification::Center)]); let _ = b.create_tag(Some("r"), &[("justification", &gtk::Justification::Right)]); let _ = b.create_tag(Some("j"), &[("justification", &gtk::Justification::Fill)]);
}
fn render(buf: &gtk::TextBuffer, text: &str) {
    buf.set_text("");
    for (n, line) in text.split('\n').enumerate() {
        let (al, bl, body) = split_line(line); let mut base: Vec<&str> = vec![];
        match al { "[c] " => base.push("c"), "[r] " => base.push("r"), "[j] " => base.push("j"), _ => {} }
        let mut prefix = String::new();
        match bl { "# " => base.push("h1"), "## " => base.push("h2"), "### " => base.push("h3"), "> " => base.push("q"), "" => {}, "- " => { base.push("li"); prefix = "• ".into(); } o => { base.push("li"); prefix = o.to_string(); } }
        let ch: Vec<char> = body.chars().collect(); let (mut b, mut i, mut u, mut s) = (false, false, false, false); let mut seg = prefix; let mut k = 0;
        let at = |k: usize, m: &str| m.chars().enumerate().all(|(j, c)| ch.get(k + j) == Some(&c));
        let flush = |seg: &mut String, b: bool, i: bool, u: bool, s: bool| {
            if seg.is_empty() { return } let mut t = base.clone(); if b { t.push("b") } if i { t.push("i") } if u { t.push("u") } if s { t.push("s") }
            let mut e = buf.end_iter(); buf.insert_with_tags_by_name(&mut e, seg, &t); seg.clear(); };
        while k < ch.len() {
            if at(k, "**") { flush(&mut seg, b, i, u, s); b = !b; k += 2; } else if at(k, "__") { flush(&mut seg, b, i, u, s); u = !u; k += 2; }
            else if at(k, "~~") { flush(&mut seg, b, i, u, s); s = !s; k += 2; } else if ch[k] == '*' { flush(&mut seg, b, i, u, s); i = !i; k += 1; }
            else { seg.push(ch[k]); k += 1; }
        }
        flush(&mut seg, b, i, u, s);
        if n + 1 < text.split('\n').count() { let mut e = buf.end_iter(); buf.insert(&mut e, "\n"); }
    }
}
fn text_body(d: &Value, mark: Rc<dyn Fn()>) -> (gtk::Widget, Rc<dyn Fn() -> Value>) {
    let h = d["content"]["html"].as_str().unwrap_or(""); let complex = core::html_has_complex(h);
    let ed = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).build(); ed.add_css_class("docpage");
    let buf = ed.buffer(); buf.set_text(&core::html_to_markup(h));
    let pv = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).editable(false).cursor_visible(false).build(); pv.add_css_class("docpage");
    let pb = pv.buffer(); make_tags(&pb); render(&pb, &tv_text(&buf));
    { let pb = pb.clone(); buf.connect_changed(move |b| { render(&pb, &tv_text(b)); mark(); }); }
    let (r, rs) = ribbon();
    let w = |l: &str, rr: &str| { let b = buf.clone(); let (l, rr) = (l.to_string(), rr.to_string()); move || wrap_sel(&b, &l, &rr) };
    let ln = |p: &str, a: bool| { let b = buf.clone(); let p = p.to_string(); move || line_op(&b, &p, a) };
    r.append(&tb("N", "Negrita (**texto**)", w("**", "**"))); r.append(&tb("K", "Cursiva (*texto*)", w("*", "*"))); r.append(&tb("S", "Subrayado (__texto__)", w("__", "__"))); r.append(&tb("T̶", "Tachado (~~texto~~)", w("~~", "~~")));
    r.append(&sep()); r.append(&tb("Título 1", "# ", ln("# ", false))); r.append(&tb("Título 2", "## ", ln("## ", false))); r.append(&tb("Título 3", "### ", ln("### ", false)));
    r.append(&sep()); r.append(&tb("• Lista", "Lista", ln("- ", false))); r.append(&tb("1. Lista", "Lista numerada", ln("1. ", false))); r.append(&tb("❝ Cita", "Cita", ln("> ", false)));
    r.append(&sep()); r.append(&tb("⬅", "Izquierda", ln("[l] ", true))); r.append(&tb("↔", "Centrar", ln("[c] ", true))); r.append(&tb("➡", "Derecha", ln("[r] ", true))); r.append(&tb("☰", "Justificar", ln("[j] ", true)));
    r.append(&sep());
    let fe = gtk::Entry::builder().placeholder_text("Buscar").width_chars(12).build(); let re = gtk::Entry::builder().placeholder_text("Reemplazar por").width_chars(12).build();
    { let (b, fe, re) = (buf.clone(), fe.clone(), re.clone()); r.append(&tb("Reemplazar todo", "Sustituye todas las coincidencias", move || { let f = fe.text().to_string(); if !f.is_empty() { let t = tv_text(&b).replace(&f, &re.text()); b.set_text(&t); } })); }
    r.append(&fe); r.append(&re);
    let sc1 = gtk::ScrolledWindow::builder().child(&ed).hexpand(true).vexpand(true).build(); let sc2 = gtk::ScrolledWindow::builder().child(&pv).hexpand(true).vexpand(true).build();
    let paned = gtk::Paned::new(gtk::Orientation::Horizontal); paned.set_start_child(Some(&sc1)); paned.set_end_child(Some(&sc2)); paned.set_vexpand(true); paned.set_position(420);
    let v = vbox(0); v.append(&rs);
    if complex { let l = lbl("Este documento tiene tablas o imágenes que el editor de escritorio no conserva al guardar: edítalo en el navegador si las necesitas."); l.add_css_class("err"); l.set_margin_start(10); v.append(&l); }
    let hint = dim("Izquierda: texto con marcas · Derecha: vista previa con formato"); hint.set_margin_start(10); v.append(&hint); v.append(&paned);
    let get: Rc<dyn Fn() -> Value> = Rc::new(move || { let t = tv_text(&buf); json!({"html": if t.is_empty() { "<p><br></p>".to_string() } else { core::markup_to_html(&t) }}) });
    (v.upcast(), get)
}

// ---------------------------------------------------------------- hoja de cálculo
#[derive(Clone, Default, PartialEq)]
struct St { b: bool, i: bool, u: bool, a: Option<char>, bg: Option<String>, fg: Option<String> }
fn f_b(s: &mut St) -> &mut bool { &mut s.b }
fn f_i(s: &mut St) -> &mut bool { &mut s.i }
fn f_u(s: &mut St) -> &mut bool { &mut s.u }
type Styles = HashMap<(usize, usize), St>;
struct Sh { rows: Vec<Vec<String>>, styles: Styles, a: (usize, usize), e: (usize, usize), dr: usize, dc: usize, undo: Vec<(Vec<Vec<String>>, Styles)>, redo: Vec<(Vec<Vec<String>>, Styles)> }
struct SheetUi { sh: RefCell<Sh>, grid: gtk::Grid, cells: RefCell<Vec<Vec<gtk::Label>>>, fx: gtk::Entry, pos: gtk::Label, mark: Rc<dyn Fn()>, win: gtk::ApplicationWindow }
fn shift(st: &mut Styles, row: bool, at: usize, d: isize) {
    let old = std::mem::take(st);
    for ((r, c), v) in old { let k = if row { r } else { c };
        let nk = if k >= at { let n = k as isize + d; if n < at as isize { continue } n as usize } else { k };
        st.insert(if row { (nk, c) } else { (r, nk) }, v); }
}
impl SheetUi {
    fn rect(&self) -> (usize, usize, usize, usize) { let s = self.sh.borrow(); (s.a.0.min(s.e.0), s.a.1.min(s.e.1), s.a.0.max(s.e.0), s.a.1.max(s.e.1)) }
    fn snap(&self) { let mut s = self.sh.borrow_mut(); let x = (s.rows.clone(), s.styles.clone()); s.undo.push(x); if s.undo.len() > 60 { s.undo.remove(0); } s.redo.clear(); }
    fn undo(self: &Rc<Self>, redo: bool) {
        { let mut s = self.sh.borrow_mut(); let cur = (s.rows.clone(), s.styles.clone());
          let prev = if redo { s.redo.pop() } else { s.undo.pop() }; let Some(p) = prev else { return };
          if redo { s.undo.push(cur); } else { s.redo.push(cur); } s.rows = p.0; s.styles = p.1;
          if row { if add { core::fix_rows(&mut s.rows, &|r, c| Some((if r >= at { r + n } else { r }, c))); }
                   else { core::fix_rows(&mut s.rows, &|r, c| if r >= at && r < at + n { None } else { Some((if r >= at + n { r - n } else { r }, c)) }); } }
          else if add { core::fix_rows(&mut s.rows, &|r, c| Some((r, if c >= at { c + n } else { c }))); }
          else { core::fix_rows(&mut s.rows, &|r, c| if c >= at && c < at + n { None } else { Some((r, if c >= at + n { c - n } else { c })) }); }
          let (nr, nc) = (s.rows.len(), s.rows[0].len()); s.dr = s.dr.min(nr); s.dc = s.dc.min(nc); s.a = (s.a.0.min(s.dr - 1), s.a.1.min(s.dc - 1)); s.e = s.a; }
        self.rebuild(); (self.mark)();
    }
    fn rebuild(self: &Rc<Self>) {
        while let Some(ch) = self.grid.first_child() { self.grid.remove(&ch); }
        let (dr, dc) = { let s = self.sh.borrow(); (s.dr, s.dc) };
        let corner = gtk::Label::new(None); corner.add_css_class("chead"); self.grid.attach(&corner, 0, 0, 1, 1);
        for c in 0..dc { let l = gtk::Label::new(Some(&core::col_name(c))); l.add_css_class("chead"); l.set_size_request(90, -1); self.grid.attach(&l, c as i32 + 1, 0, 1, 1); }
        let mut all = vec![];
        for r in 0..dr {
            let l = gtk::Label::new(Some(&(r + 1).to_string())); l.add_css_class("chead"); self.grid.attach(&l, 0, r as i32 + 1, 1, 1);
            let mut row = vec![];
            for c in 0..dc {
                let cell = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build(); cell.add_css_class("cell"); cell.set_size_request(90, 24);
                let g = gtk::GestureClick::new(); let me = self.clone();
                g.connect_pressed(move |g, n, _, _| { let ext = g.current_event_state().contains(gtk::gdk::ModifierType::SHIFT_MASK); me.select(r, c, ext); me.grid.grab_focus(); if n == 2 { me.fx.grab_focus(); } });
                cell.add_controller(g); self.grid.attach(&cell, c as i32 + 1, r as i32 + 1, 1, 1); row.push(cell);
            }
            all.push(row);
        }
        *self.cells.borrow_mut() = all; self.refresh();
    }
    fn refresh(&self) {
        let s = self.sh.borrow(); let cells = self.cells.borrow(); let mut cache = Cache::new(); let (r0, c0, r1, c1) = (s.a.0.min(s.e.0), s.a.1.min(s.e.1), s.a.0.max(s.e.0), s.a.1.max(s.e.1));
        for (r, row) in cells.iter().enumerate() { for (c, l) in row.iter().enumerate() {
            let v = core::value(&s.rows, r, c, &mut cache, 0); l.set_label(&v.show());
            let st = s.styles.get(&(r, c)).cloned().unwrap_or_default();
            let mut cls = vec!["cell".to_string()];
            if r >= r0 && r <= r1 && c >= c0 && c <= c1 { cls.push("cin".into()); } if (r, c) == s.a { cls.push("csel".into()); }
            if st.b { cls.push("xB".into()); } if st.i { cls.push("xI".into()); } if st.u { cls.push("xU".into()); }
            if let Some(b) = &st.bg { let k = ccls(false, b); if !k.is_empty() { cls.push(k); } } if let Some(f) = &st.fg { let k = ccls(true, f); if !k.is_empty() { cls.push(k); } }
            let refs: Vec<&str> = cls.iter().map(|x| x.as_str()).collect(); l.set_css_classes(&refs);
            l.set_xalign(match st.a { Some('c') => 0.5, Some('r') => 1.0, Some(_) => 0.0, None => if v.is_num() { 1.0 } else { 0.0 } });
        } }
    }
    fn select(&self, r: usize, c: usize, ext: bool) {
        { let mut s = self.sh.borrow_mut(); if ext { s.e = (r, c); } else { s.a = (r, c); s.e = (r, c); } }
        let (a, raw) = { let s = self.sh.borrow(); (s.a, s.rows[s.a.0][s.a.1].clone()) };
        self.fx.set_text(&raw); self.pos.set_label(&format!("{}{}", core::col_name(a.1), a.0 + 1)); self.refresh();
    }
    fn set_range(&self, f: impl Fn(&mut String)) { let (r0, c0, r1, c1) = self.rect(); { let mut s = self.sh.borrow_mut(); for r in r0..=r1 { for c in c0..=c1 { f(&mut s.rows[r][c]); } } } }
    fn style(&self, f: impl Fn(&mut St)) {
        self.snap(); let (r0, c0, r1, c1) = self.rect();
        { let mut s = self.sh.borrow_mut(); for r in r0..=r1 { for c in c0..=c1 { f(s.styles.entry((r, c)).or_default()); } } s.styles.retain(|_, v| *v != St::default()); }
        self.refresh(); (self.mark)();
    }
    fn toggle(&self, g: fn(&mut St) -> &mut bool) { let a = self.sh.borrow().a; let mut cur = self.sh.borrow().styles.get(&a).cloned().unwrap_or_default(); let on = !*g(&mut cur); self.style(move |s| *g(s) = on); }
    fn commit(&self, text: String) { self.snap(); let a = self.sh.borrow().a; self.sh.borrow_mut().rows[a.0][a.1] = text; self.refresh(); (self.mark)(); }
    fn clear(&self) { self.snap(); self.set_range(|s| s.clear()); let (a, raw) = { let s = self.sh.borrow(); (s.a, s.rows[s.a.0][s.a.1].clone()) }; let _ = a; self.fx.set_text(&raw); self.refresh(); (self.mark)(); }
    fn copy(&self, cut: bool) {
        let (r0, c0, r1, c1) = self.rect(); let t: String = { let s = self.sh.borrow(); (r0..=r1).map(|r| (c0..=c1).map(|c| s.rows[r][c].clone()).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n") };
        self.win.clipboard().set_text(&t); if cut { self.clear(); }
    }
    fn paste(self: &Rc<Self>) {
        let me = self.clone();
        self.win.clipboard().read_text_async(gtk::gio::Cancellable::NONE, move |r| { if let Ok(Some(t)) = r {
            me.snap(); { let mut s = me.sh.borrow_mut(); let (a0, a1) = s.a; let (nr, nc) = (s.rows.len(), s.rows[0].len());
                for (i, l) in t.to_string().lines().enumerate() { for (j, v) in l.split('\t').enumerate() { if a0 + i < nr && a1 + j < nc { s.rows[a0 + i][a1 + j] = v.to_string(); } } } }
            me.refresh(); (me.mark)(); } });
    }
    fn sort(&self, asc: bool) {
        self.snap();
        let (r0, c0, r1, _) = self.rect(); let col = self.sh.borrow().a.1;
        { let mut s = self.sh.borrow_mut(); let last = if r1 > r0 { r1 } else { (r0..s.rows.len()).rev().find(|&r| s.rows[r].iter().any(|v| !v.is_empty())).unwrap_or(r0) };
          let start = if r1 > r0 { r0 } else { 0 }; let _ = c0;
          let keys: Vec<(String, Option<f64>)> = (start..=last).map(|r| { let mut c = Cache::new(); let v = core::value(&s.rows, r, col, &mut c, 0); (v.show(), v.show().replace(',', ".").parse::<f64>().ok()) }).collect();
          let mut idx: Vec<usize> = (0..keys.len()).collect();
          idx.sort_by(|&x, &y| { let o = match (keys[x].1, keys[y].1) { (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal), _ => keys[x].0.to_lowercase().cmp(&keys[y].0.to_lowercase()) }; if asc { o } else { o.reverse() } });
          let old: Vec<Vec<String>> = (start..=last).map(|r| s.rows[r].clone()).collect(); for (k, &i) in idx.iter().enumerate() { s.rows[start + k] = old[i].clone(); } }
        self.refresh(); (self.mark)();
    }
    fn autosum(&self) {
        let (r0, c0, r1, c1) = self.rect(); let col = core::col_name(c0);
        self.snap();
        { let mut s = self.sh.borrow_mut();
          if r1 > r0 && c0 == c1 && r1 + 1 < s.rows.len() { s.rows[r1 + 1][c0] = format!("=SUM({}{}:{}{})", col, r0 + 1, col, r1 + 1); }
          else if r0 > 0 { let mut c = Cache::new(); let mut k = r0; while k > 0 && core::value(&s.rows, k - 1, c0, &mut c, 0).is_num() { k -= 1; } if k < r0 { s.rows[r0][c0] = format!("=SUM({}{}:{}{})", col, k + 1, col, r0); } } }
        let raw = { let s = self.sh.borrow(); s.rows[s.a.0][s.a.1].clone() }; self.fx.set_text(&raw); self.refresh(); (self.mark)();
    }
    fn structure(self: &Rc<Self>, row: bool, add: bool) {
        self.snap(); let (r0, c0, r1, c1) = self.rect(); let (at, n) = if row { (r0, r1 - r0 + 1) } else { (c0, c1 - c0 + 1) };
        { let mut s = self.sh.borrow_mut();
          if row { if add { for _ in 0..n { let w = s.rows[0].len(); s.rows.insert(at, vec![String::new(); w]); } s.dr += n; shift(&mut s.styles, true, at, n as isize); }
                   else if s.rows.len() > n + 1 { for _ in 0..n { s.rows.remove(at); } shift(&mut s.styles, true, at, -(n as isize)); s.dr = s.dr.saturating_sub(n).max(5); } }
          else { if add { for r in s.rows.iter_mut() { for _ in 0..n { r.insert(at, String::new()); } } s.dc += n; shift(&mut s.styles, false, at, n as isize); }
                 else if s.rows[0].len() > n + 1 { for r in s.rows.iter_mut() { for _ in 0..n { r.remove(at); } } shift(&mut s.styles, false, at, -(n as isize)); s.dc = s.dc.saturating_sub(n).max(4); } }
          let (nr, nc) = (s.rows.len(), s.rows[0].len()); s.dr = s.dr.min(nr); s.dc = s.dc.min(nc); s.a = (s.a.0.min(nr - 1), s.a.1.min(nc - 1)); s.e = s.a; let _ = (r1, c1); }
        self.rebuild(); (self.mark)();
    }
    fn fill(self: &Rc<Self>, down: bool) {
        let (r0, c0, r1, c1) = self.rect(); if (down && r1 <= r0) || (!down && c1 <= c0) { self.pos.set_label("Selecciona un rango: se copia la primera fila o columna"); return }
        self.snap(); { let mut s = self.sh.borrow_mut(); core::fill(&mut s.rows, r0, c0, r1, c1, down); } self.refresh(); (self.mark)();
    }
    fn series(self: &Rc<Self>) {
        let (r0, c0, r1, c1) = self.rect(); if r1 <= r0 { self.pos.set_label("Selecciona un rango de varias filas"); return }
        self.snap(); { let mut s = self.sh.borrow_mut(); core::series(&mut s.rows, r0, c0, r1, c1); } self.refresh(); (self.mark)();
    }
    fn find_dlg(self: &Rc<Self>) {
        let (w, b) = tools::modal(&self.win, "Buscar en la hoja");
        let q = gtk::Entry::builder().placeholder_text("Buscar").build(); let r = gtk::Entry::builder().placeholder_text("Reemplazar por (opcional)").build(); let info = dim("");
        b.append(&q); b.append(&r); b.append(&info);
        let (m1, q1, i1) = (self.clone(), q.clone(), info.clone());
        let (m2, q2, r2, i2) = (self.clone(), q.clone(), r.clone(), info.clone()); let w3 = w.clone();
        tools::buttons(&b, vec![
            ("Siguiente", "", tools::cb(move || { let a = m1.sh.borrow().a; let hit = core::find(&m1.sh.borrow().rows, &q1.text(), a); match hit { Some((rr, cc)) => { i1.set_label(""); m1.select(rr, cc, false); } None => i1.set_label("No se encontró") } })),
            ("Reemplazar todo", "flat", tools::cb(move || { m2.snap(); let n = { let mut s = m2.sh.borrow_mut(); core::replace_all(&mut s.rows, &q2.text(), &r2.text()) }; if n == 0 { m2.undo(false); i2.set_label("No se encontró"); } else { i2.set_label(&format!("{} celdas cambiadas", n)); m2.refresh(); (m2.mark)(); } })),
            ("Cerrar", "flat", tools::cb(move || w3.close())),
        ]);
        w.present();
    }
    fn more(self: &Rc<Self>, rows: bool) { { let mut s = self.sh.borrow_mut(); if rows { s.dr = (s.dr + 20).min(s.rows.len()); } else { s.dc = (s.dc + 6).min(s.rows[0].len()); } } self.rebuild(); }
    fn go(&self, dr: isize, dc: isize, ext: bool) {
        let (cur, mr, mc) = { let s = self.sh.borrow(); (if ext { s.e } else { s.a }, s.dr, s.dc) };
        let r = (cur.0 as isize + dr).clamp(0, mr as isize - 1) as usize; let c = (cur.1 as isize + dc).clamp(0, mc as isize - 1) as usize; self.select(r, c, ext);
    }
}
fn sheet_body(c: &Ctx, d: &Value, mark: Rc<dyn Fn()>) -> (gtk::Widget, Rc<dyn Fn() -> Value>) {
    let j = &d["content"];
    let mut rows: Vec<Vec<String>> = j["rows"].as_array().map(|a| a.iter().map(|r| r.as_array().map(|x| x.iter().map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string().trim_matches('"').replace("null", ""))).collect()).unwrap_or_default()).collect()).unwrap_or_default();
    let w = rows.iter().map(|r| r.len()).max().unwrap_or(0).max(26); for r in rows.iter_mut() { r.resize(w, String::new()); } while rows.len() < 60 { rows.push(vec![String::new(); w]); }
    let mut styles: Styles = HashMap::new();
    if let Some(o) = j["styles"].as_object() { for (k, v) in o { let mut p = k.split(','); if let (Some(r), Some(cc)) = (p.next().and_then(|x| x.parse::<usize>().ok()), p.next().and_then(|x| x.parse::<usize>().ok())) {
        styles.insert((r, cc), St { b: v["b"].as_i64() == Some(1), i: v["i"].as_i64() == Some(1), u: v["u"].as_i64() == Some(1), a: v["a"].as_str().and_then(|s| s.chars().next()), bg: v["bg"].as_str().map(String::from), fg: v["fg"].as_str().map(String::from) }); } } }
    if let Some(b) = j["bold"].as_array() { for k in b.iter().filter_map(|x| x.as_str()) { let mut p = k.split(','); if let (Some(r), Some(cc)) = (p.next().and_then(|x| x.parse::<usize>().ok()), p.next().and_then(|x| x.parse::<usize>().ok())) { styles.entry((r, cc)).or_default().b = true; } } }
    let (mut lr, mut lc) = (0, 0); for (r, row) in rows.iter().enumerate() { for (cc, v) in row.iter().enumerate() { if !v.is_empty() { lr = lr.max(r); lc = lc.max(cc); } } }
    let (dr, dc) = ((lr + 15).max(20).min(rows.len()), (lc + 3).max(8).min(w));
    let fx = gtk::Entry::builder().hexpand(true).build(); let pos = gtk::Label::new(Some("A1")); pos.set_width_chars(5);
    let ui = Rc::new(SheetUi { sh: RefCell::new(Sh { rows, styles, a: (0, 0), e: (0, 0), dr, dc, undo: vec![], redo: vec![] }), grid: gtk::Grid::new(), cells: RefCell::new(vec![]), fx: fx.clone(), pos: pos.clone(), mark, win: c.win.clone() });
    ui.grid.set_focusable(true); ui.rebuild();
    let (r, rs) = ribbon();
    macro_rules! t { ($l:expr, $tip:expr, |$u:ident| $body:expr) => {{ let $u = ui.clone(); r.append(&tb($l, $tip, move || { let $u = &$u; $body })); }}; }
    t!("↶", "Deshacer", |u| u.undo(false)); t!("↷", "Rehacer", |u| u.undo(true)); r.append(&sep());
    t!("N", "Negrita", |u| u.toggle(f_b)); t!("K", "Cursiva", |u| u.toggle(f_i)); t!("S", "Subrayado", |u| u.toggle(f_u)); r.append(&sep());
    t!("⬅", "Izquierda", |u| u.style(|s| s.a = Some('l'))); t!("↔", "Centrar", |u| u.style(|s| s.a = Some('c'))); t!("➡", "Derecha", |u| u.style(|s| s.a = Some('r')));
    { let u = ui.clone(); r.append(&palette_btn("Relleno", false, move |c| u.style(|s| s.bg = c.clone()))); } { let u = ui.clone(); r.append(&palette_btn("Color", true, move |c| u.style(|s| s.fg = c.clone()))); }
    r.append(&sep()); t!("Σ", "Autosuma", |u| u.autosum()); t!("A→Z", "Ordenar ascendente por la columna", |u| u.sort(true)); t!("Z→A", "Ordenar descendente", |u| u.sort(false));
    t!("↓ Rellenar", "Rellenar hacia abajo (copia la primera fila; ajusta fórmulas)", |u| u.fill(true)); t!("→ Rellenar", "Rellenar a la derecha", |u| u.fill(false)); t!("Serie", "Serie numérica hacia abajo", |u| u.series()); t!("Buscar", "Buscar y reemplazar", |u| u.find_dlg()); r.append(&sep());
    t!("+ Fila", "Insertar fila", |u| u.structure(true, true)); t!("− Fila", "Eliminar fila", |u| u.structure(true, false)); t!("+ Col", "Insertar columna", |u| u.structure(false, true)); t!("− Col", "Eliminar columna", |u| u.structure(false, false)); r.append(&sep());
    t!("Más filas", "Mostrar 20 filas más", |u| u.more(true)); t!("Más columnas", "Mostrar 6 columnas más", |u| u.more(false));
    let mut names = vec!["ƒx Función"]; names.extend(FUNCS.iter().copied()); let dd = gtk::DropDown::from_strings(&names);
    { let fx = fx.clone(); dd.connect_selected_notify(move |d| { let i = d.selected() as usize; if i > 0 { fx.set_text(&format!("={}(", FUNCS[i - 1])); fx.grab_focus(); fx.set_position(-1); d.set_selected(0); } }); }
    r.append(&dd);
    { let u = ui.clone(); fx.connect_activate(move |e| { u.commit(e.text().to_string()); u.go(1, 0, false); u.grid.grab_focus(); }); }
    let key = gtk::EventControllerKey::new();
    { let u = ui.clone(); key.connect_key_pressed(move |_, k, _, st| {
        use gtk::gdk::{Key, ModifierType}; let (ctrl, shift) = (st.contains(ModifierType::CONTROL_MASK), st.contains(ModifierType::SHIFT_MASK));
        match k {
            Key::Up => u.go(-1, 0, shift), Key::Down => u.go(1, 0, shift), Key::Left => u.go(0, -1, shift), Key::Right => u.go(0, 1, shift),
            Key::Delete | Key::BackSpace => u.clear(), Key::Return | Key::F2 => { u.fx.grab_focus(); u.fx.set_position(-1); }
            _ if ctrl => match k.to_unicode().map(|c| c.to_ascii_lowercase()) { Some('c') => u.copy(false), Some('x') => u.copy(true), Some('v') => u.paste(), Some('z') => u.undo(false), Some('y') => u.undo(true),
                Some('b') => u.toggle(f_b), Some('i') => u.toggle(f_i), Some('u') => u.toggle(f_u), _ => return glib::Propagation::Proceed },
            _ => match k.to_unicode() { Some(ch) if !ch.is_control() => { u.fx.set_text(&ch.to_string()); u.fx.grab_focus(); u.fx.set_position(-1); } _ => return glib::Propagation::Proceed },
        }
        glib::Propagation::Stop }); }
    ui.grid.add_controller(key);
    let bar = hbox(6); bar.set_margin_start(8); bar.set_margin_end(8); bar.set_margin_top(4); bar.set_margin_bottom(4); bar.append(&pos); bar.append(&lbl("ƒx")); bar.append(&fx);
    let sc = gtk::ScrolledWindow::builder().child(&ui.grid).hexpand(true).vexpand(true).build();
    let v = vbox(0); v.append(&rs); v.append(&bar); v.append(&sc);
    let u = ui.clone();
    let get: Rc<dyn Fn() -> Value> = Rc::new(move || { let s = u.sh.borrow(); let mut st = serde_json::Map::new();
        for ((r, c), x) in &s.styles { let mut o = serde_json::Map::new(); if x.b { o.insert("b".into(), json!(1)); } if x.i { o.insert("i".into(), json!(1)); } if x.u { o.insert("u".into(), json!(1)); }
            if let Some(a) = x.a { o.insert("a".into(), json!(a.to_string())); } if let Some(b) = &x.bg { o.insert("bg".into(), json!(b)); } if let Some(f) = &x.fg { o.insert("fg".into(), json!(f)); } st.insert(format!("{},{}", r, c), Value::Object(o)); }
        json!({"rows": s.rows, "styles": st}) });
    (v.upcast(), get)
}

// ---------------------------------------------------------------- presentaciones
#[derive(Clone)] struct Sl { layout: String, title: String, body: String, body2: String }
fn paint(cr: &Context, w: f64, _h: f64, s: &Sl, th: &Theme, lay: &[SlideLayout]) {
    let Some(l) = lay.iter().find(|l| l.key == s.layout).or(lay.first()) else { return };
    let u = w / 28.0; let col = |h: &str| { let (r, g, b) = rgb(h); cr.set_source_rgb(r, g, b); };
    col(if l.sec { &th.accent } else { &th.bg }); cr.rectangle(0.0, 0.0, w, 15.75 * u); let _ = cr.fill();
    if !l.sec { let dd = match th.deco.as_str() { "top" => Some((0.0, 0.0, 28.0, 0.6)), "left" => Some((0.0, 0.0, 0.7, 15.75)), "bottom" => Some((0.0, 15.1, 28.0, 0.65)), _ => None };
        if let Some((x, y, ww, hh)) = dd { col(&th.accent); cr.rectangle(x * u, y * u, ww * u, hh * u); let _ = cr.fill(); } }
    let fam = if th.font.contains("Courier") { "Monospace" } else if th.font.contains("Times") || th.font.contains("Georgia") || th.font.contains("Serif") { "Serif" } else { "Sans" };
    let one = |g: &Geo, text: &str, title: bool| {
        let lines: Vec<String> = text.lines().filter(|x| !x.trim().is_empty()).map(|x| if g.bul { format!("• {}", x.trim_start_matches(|c| c == '-' || c == '•' || c == '*' || c == ' ')) } else { x.to_string() }).collect();
        if lines.is_empty() { return }
        let size = g.pt as f64 * 0.0352778 * u; let _ = cr.save(); cr.select_font_face(fam, FontSlant::Normal, if g.bold { FontWeight::Bold } else { FontWeight::Normal }); cr.set_font_size(size);
        let (bx, by, bw, bh) = (g.x as f64 * u, g.y as f64 * u, g.w as f64 * u, g.h as f64 * u); let cw = size * 0.52; let maxc = (((bw - 0.4 * u) / cw).floor() as usize).max(4);
        let mut out: Vec<String> = vec![];
        for ln in lines { let mut cur = String::new(); for word in ln.split_whitespace() { if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > maxc { out.push(std::mem::take(&mut cur)); } if !cur.is_empty() { cur.push(' '); } cur.push_str(word); } out.push(cur); }
        let lh = size * 1.25; let total = lh * out.len() as f64; let mut y = if title { by + ((bh - total) / 2.0).max(0.0) } else { by + 0.2 * u };
        cr.rectangle(bx, by, bw, bh); cr.clip(); col(if title { if l.sec { "#ffffff" } else { &th.title } } else { &th.text });
        for ln in &out { y += lh; let wpx = ln.chars().count() as f64 * cw; let x = if g.center { bx + ((bw - wpx) / 2.0).max(0.1 * u) } else { bx + 0.2 * u }; cr.move_to(x, y - size * 0.25); let _ = cr.show_text(ln); }
        let _ = cr.restore();
    };
    one(&l.t, &s.title, true); if let Some(b) = &l.b { one(b, &s.body, false); } if let Some(c) = &l.c { one(c, &s.body2, false); }
}
struct SlUi { theme: RefCell<String>, slides: RefCell<Vec<Sl>>, cur: Cell<usize>, st: Rc<OfficeStatus>, main: gtk::DrawingArea, thumbs: gtk::Box, das: RefCell<Vec<gtk::DrawingArea>>,
    title: gtk::Entry, body: gtk::TextView, body2: gtk::TextView, b2box: gtk::Box, layout: gtk::DropDown, loading: Cell<bool>, mark: Rc<dyn Fn()>, win: gtk::ApplicationWindow }
impl SlUi {
    fn theme(&self) -> Theme { let id = self.theme.borrow().clone(); self.st.themes.iter().find(|t| t.id == id).or(self.st.themes.first()).cloned().unwrap_or_default() }
    fn draw_idx(self: &Rc<Self>, da: &gtk::DrawingArea, i: Option<usize>) {
        let wk = Rc::downgrade(self);
        da.set_draw_func(move |_, cr, w, h| { if let Some(u) = wk.upgrade() { let idx = i.unwrap_or(u.cur.get()); let sl = u.slides.borrow(); if let Some(s) = sl.get(idx) { paint(cr, w as f64, h as f64, s, &u.theme(), &u.st.layouts); } } });
    }
    fn redraw(&self) { self.main.queue_draw(); for d in self.das.borrow().iter() { d.queue_draw(); } }
    fn rebuild_thumbs(self: &Rc<Self>) {
        while let Some(c) = self.thumbs.first_child() { self.thumbs.remove(&c); } self.das.borrow_mut().clear();
        for i in 0..self.slides.borrow().len() {
            let da = gtk::DrawingArea::builder().content_width(160).content_height(90).build(); self.draw_idx(&da, Some(i));
            let b = gtk::Button::new(); b.add_css_class("flat"); b.add_css_class("slidethumb"); if i == self.cur.get() { b.add_css_class("active"); } b.set_child(Some(&da));
            let me = self.clone(); b.connect_clicked(move |_| me.select(i));
            let row = hbox(4); row.append(&dim(&(i + 1).to_string())); row.append(&b); self.thumbs.append(&row); self.das.borrow_mut().push(da);
        }
    }
    fn select(self: &Rc<Self>, i: usize) {
        let n = self.slides.borrow().len(); if n == 0 { return } let i = i.min(n - 1); self.cur.set(i); self.rebuild_thumbs();
        let s = self.slides.borrow()[i].clone(); self.loading.set(true);
        self.title.set_text(&s.title); self.body.buffer().set_text(&s.body); self.body2.buffer().set_text(&s.body2);
        let li = self.st.layouts.iter().position(|l| l.key == s.layout).unwrap_or(0); self.layout.set_selected(li as u32); self.layout_vis(&s.layout);
        self.loading.set(false); self.main.queue_draw();
    }
    fn layout_vis(&self, key: &str) { if let Some(l) = self.st.layouts.iter().find(|l| l.key == key) { self.body.set_visible(l.b.is_some()); self.b2box.set_visible(l.c.is_some()); } }
    fn edit(&self, f: impl Fn(&mut Sl)) { if self.loading.get() { return } let i = self.cur.get(); if let Some(s) = self.slides.borrow_mut().get_mut(i) { f(s); } self.redraw(); (self.mark)(); }
    fn present(self: &Rc<Self>) {
        let w = gtk::Window::builder().transient_for(&self.win).build(); let da = gtk::DrawingArea::builder().hexpand(true).vexpand(true).build();
        let idx = Rc::new(Cell::new(self.cur.get())); let wk = Rc::downgrade(self); let i2 = idx.clone();
        da.set_draw_func(move |_, cr, ww, hh| { cr.set_source_rgb(0.0, 0.0, 0.0); let _ = cr.paint(); if let Some(u) = wk.upgrade() { let sl = u.slides.borrow(); if let Some(s) = sl.get(i2.get()) {
            let sc = (ww as f64 / 28.0).min(hh as f64 / 15.75); let _ = cr.save(); cr.translate((ww as f64 - 28.0 * sc) / 2.0, (hh as f64 - 15.75 * sc) / 2.0); paint(cr, 28.0 * sc, 15.75 * sc, s, &u.theme(), &u.st.layouts); let _ = cr.restore(); } } });
        let n = self.slides.borrow().len();
        let step = { let (idx, da, w) = (idx.clone(), da.clone(), w.clone()); move |d: isize| { let k = idx.get() as isize + d; if k >= n as isize { w.close(); return } idx.set(k.max(0) as usize); da.queue_draw(); } };
        let step = Rc::new(step); let key = gtk::EventControllerKey::new();
        { let (step, w) = (step.clone(), w.clone()); key.connect_key_pressed(move |_, k, _, _| { use gtk::gdk::Key; match k { Key::Right | Key::Down | Key::space | Key::Page_Down | Key::Return => step(1), Key::Left | Key::Up | Key::Page_Up | Key::BackSpace => step(-1), Key::Escape => w.close(), _ => return glib::Propagation::Proceed } glib::Propagation::Stop }); }
        w.add_controller(key); let g = gtk::GestureClick::new(); { let step = step.clone(); g.connect_pressed(move |_, _, _, _| step(1)); } da.add_controller(g);
        w.set_child(Some(&da)); w.fullscreen(); w.present();
    }
}
fn slides_body(c: &Ctx, d: &Value, mark: Rc<dyn Fn()>) -> (gtk::Widget, Rc<dyn Fn() -> Value>) {
    let j = &d["content"]; let st = c.st.clone();
    let mut slides: Vec<Sl> = j["slides"].as_array().map(|a| a.iter().enumerate().map(|(i, o)| Sl { layout: o["layout"].as_str().unwrap_or(if i == 0 { "title" } else { "content" }).into(), title: o["title"].as_str().unwrap_or("").into(), body: o["body"].as_str().unwrap_or("").into(), body2: o["body2"].as_str().unwrap_or("").into() }).collect()).unwrap_or_default();
    if slides.is_empty() { slides.push(Sl { layout: "title".into(), title: String::new(), body: String::new(), body2: String::new() }); }
    let lnames: Vec<&str> = st.layouts.iter().map(|l| l.name.as_str()).collect(); let layout = gtk::DropDown::from_strings(&lnames);
    let body = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).build(); let body2 = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).build();
    let b2box = vbox(2); b2box.append(&dim("Segunda columna")); let s2 = gtk::ScrolledWindow::builder().child(&body2).min_content_height(90).build(); b2box.append(&s2);
    let ui = Rc::new(SlUi { theme: RefCell::new(j["theme"].as_str().filter(|s| !s.is_empty()).unwrap_or("clasico").to_string()), slides: RefCell::new(slides), cur: Cell::new(0), st: st.clone(),
        main: gtk::DrawingArea::builder().hexpand(true).vexpand(true).build(), thumbs: vbox(6), das: RefCell::new(vec![]), title: gtk::Entry::new(), body: body.clone(), body2: body2.clone(), b2box: b2box.clone(), layout: layout.clone(), loading: Cell::new(false), mark, win: c.win.clone() });
    let m = ui.main.clone(); ui.draw_idx(&m, None);
    { let u = ui.clone(); ui.title.connect_changed(move |e| { let t = e.text().to_string(); u.edit(|s| s.title = t.clone()); }); }
    { let u = ui.clone(); body.buffer().connect_changed(move |b| { let t = tv_text(b); u.edit(|s| s.body = t.clone()); }); }
    { let u = ui.clone(); body2.buffer().connect_changed(move |b| { let t = tv_text(b); u.edit(|s| s.body2 = t.clone()); }); }
    { let u = ui.clone(); layout.connect_selected_notify(move |d| { if u.loading.get() { return } if let Some(l) = u.st.layouts.get(d.selected() as usize) { let k = l.key.clone(); u.edit(|s| s.layout = k.clone()); u.layout_vis(&k); } }); }
    let tn: Vec<&str> = st.themes.iter().map(|t| t.name.as_str()).collect(); let themedd = gtk::DropDown::from_strings(&tn);
    if let Some(p) = st.themes.iter().position(|t| t.id == *ui.theme.borrow()) { themedd.set_selected(p as u32); }
    { let u = ui.clone(); themedd.connect_selected_notify(move |d| { if let Some(t) = u.st.themes.get(d.selected() as usize) { *u.theme.borrow_mut() = t.id.clone(); u.redraw(); (u.mark)(); } }); }
    let (r, rs) = ribbon();
    macro_rules! t { ($l:expr, $tip:expr, |$u:ident| $body:expr) => {{ let $u = ui.clone(); r.append(&tb($l, $tip, move || { let $u = &$u; $body })); }}; }
    t!("+ Diapositiva", "Nueva diapositiva", |u| { let i = u.cur.get() + 1; u.slides.borrow_mut().insert(i, Sl { layout: "content".into(), title: String::new(), body: String::new(), body2: String::new() }); u.select(i); (u.mark)(); });
    t!("Duplicar", "Duplicar", |u| { let i = u.cur.get(); let s = u.slides.borrow()[i].clone(); u.slides.borrow_mut().insert(i + 1, s); u.select(i + 1); (u.mark)(); });
    t!("Eliminar", "Eliminar", |u| { let i = u.cur.get(); if u.slides.borrow().len() > 1 { u.slides.borrow_mut().remove(i); u.select(i.saturating_sub(1)); (u.mark)(); } });
    t!("↑", "Subir", |u| { let i = u.cur.get(); if i > 0 { u.slides.borrow_mut().swap(i, i - 1); u.select(i - 1); (u.mark)(); } });
    t!("↓", "Bajar", |u| { let i = u.cur.get(); if i + 1 < u.slides.borrow().len() { u.slides.borrow_mut().swap(i, i + 1); u.select(i + 1); (u.mark)(); } });
    r.append(&sep()); r.append(&dim("Tema")); r.append(&themedd); r.append(&sep()); t!("▶ Presentar", "Pantalla completa (Esc para salir)", |u| u.present());
    let side = gtk::ScrolledWindow::builder().child(&ui.thumbs).min_content_width(200).vexpand(true).build();
    let af = gtk::AspectFrame::new(0.5, 0.5, 16.0 / 9.0, false); af.set_child(Some(&ui.main)); af.set_hexpand(true); af.set_vexpand(true); af.set_margin_top(8); af.set_margin_bottom(8); af.set_margin_start(8); af.set_margin_end(8);
    let pnl = vbox(6); pnl.set_margin_top(8); pnl.set_margin_end(8); pnl.set_size_request(280, -1);
    pnl.append(&dim("Diseño")); pnl.append(&layout); pnl.append(&dim("Título")); pnl.append(&ui.title); pnl.append(&dim("Texto (una línea por punto)"));
    pnl.append(&gtk::ScrolledWindow::builder().child(&body).min_content_height(140).build()); pnl.append(&b2box);
    let h = hbox(0); h.append(&side); h.append(&af); h.append(&pnl); h.set_vexpand(true);
    let v = vbox(0); v.append(&rs); v.append(&h);
    ui.select(0);
    let u = ui.clone();
    let get: Rc<dyn Fn() -> Value> = Rc::new(move || json!({"theme": *u.theme.borrow(), "slides": u.slides.borrow().iter().map(|s| json!({"layout": s.layout, "title": s.title, "body": s.body, "body2": s.body2})).collect::<Vec<_>>()}));
    (v.upcast(), get)
}

// ---------------------------------------------------------------- lista y apertura
fn fmts(st: &OfficeStatus, kind: &str) -> Vec<String> {
    st.formats.get(kind).filter(|v| !v.is_empty()).cloned().unwrap_or_else(|| match kind { "sheet" => vec!["xlsx", "ods", "csv", "pdf"], "slides" => vec!["pptx", "odp", "pdf"], _ => vec!["docx", "odt", "pdf", "txt", "html", "rtf"] }.into_iter().map(String::from).collect())
}
#[derive(Clone)]
struct L { all: Rc<RefCell<Vec<DocInfo>>>, q: gtk::Entry, win: gtk::ApplicationWindow, stack: gtk::Stack, list: gtk::Box, msg: gtk::Label, st: Rc<RefCell<Option<Rc<OfficeStatus>>>>, name: gtk::Entry, imp: gtk::Entry }
impl L {
    fn load(&self) {
        while let Some(c) = self.list.first_child() { self.list.remove(&c); } self.msg.set_label("Cargando…");
        let (me, c) = (self.clone(), Config::load());
        bg(move || -> R<(OfficeStatus, Vec<DocInfo>)> { let a = Api::new(&c.server, &c.token); let st = a.office_status()?; let l = if st.available { a.docs()? } else { vec![] }; Ok((st, l)) }, move |r| match r {
            Ok((st, l)) => { me.msg.set_label(if st.available { "" } else { "Este servidor no tiene LibreOffice instalado: los documentos no están disponibles." }); *me.st.borrow_mut() = Some(Rc::new(st)); *me.all.borrow_mut() = l; me.filter(); }
            Err(e) => me.msg.set_label(&match e { api::Fail::Auth => "La sesión ha caducado: vuelve a iniciar sesión.".to_string(), _ if api::old_server(&e) => "Tu servidor no tiene los documentos: necesita SynapseBox 2.30 o superior con LibreOffice.".into(), _ => e.to_string() }) });
    }
    fn filter(&self) {
        let k = self.q.text().trim().to_lowercase(); let l: Vec<DocInfo> = self.all.borrow().iter().filter(|d| k.is_empty() || d.name.to_lowercase().contains(&k)).cloned().collect();
        while let Some(c) = self.list.first_child() { self.list.remove(&c); }
        if l.is_empty() { self.list.append(&dim(if self.all.borrow().is_empty() { "Aún no tienes documentos." } else { "Sin resultados." })); return }
        self.show(l);
    }
    fn show(&self, l: Vec<DocInfo>) {
        for d in l {
            let r = hbox(8); r.set_margin_top(4); r.set_margin_bottom(4); let col = vbox(0); col.set_hexpand(true);
            let name = lbl(&d.name); name.add_css_class("kbadge"); name.add_css_class(&format!("k-{}", d.kind)); name.set_halign(gtk::Align::Start); col.append(&name);
            col.append(&dim(&format!("{} · .{} · {}", KINDS.iter().find(|k| k.0 == d.kind).map(|k| k.1).unwrap_or(""), d.fmt, when(d.updated)))); r.append(&col);
            let (me, id) = (self.clone(), d.id.clone()); let o = btn("Abrir", ""); o.set_valign(gtk::Align::Center); o.connect_clicked(move |_| me.open(&id)); r.append(&o);
            let (me, id) = (self.clone(), d.id.clone()); let x = btn("Eliminar", "flat"); x.set_valign(gtk::Align::Center);
            x.connect_clicked(move |_| { let (m2, id) = (me.clone(), id.clone()); tools::confirm(&me.win, "El documento se eliminará del servidor.", move || { let (m3, id, c) = (m2.clone(), id.clone(), Config::load()); bg(move || Api::new(&c.server, &c.token).doc_delete(&id), move |_| m3.load()); }); });
            let (me, id) = (self.clone(), d.id.clone()); let dp = btn("Duplicar", "flat"); dp.set_valign(gtk::Align::Center);
            dp.connect_clicked(move |_| { let (m3, id, c) = (me.clone(), id.clone(), Config::load()); bg(move || Api::new(&c.server, &c.token).doc_duplicate(&id), move |r| match r { Ok(_) => m3.load(), Err(e) => m3.msg.set_label(&e.to_string()) }); });
            r.append(&dp); r.append(&x); self.list.append(&r);
        }
    }
    fn open(&self, id: &str) {
        let (me, c, id) = (self.clone(), Config::load(), id.to_string()); self.msg.set_label("Abriendo…");
        bg(move || Api::new(&c.server, &c.token).doc_get(&id), move |r| match r { Ok(d) => { me.msg.set_label(""); me.editor(&d); } Err(e) => me.msg.set_label(&e.to_string()) });
    }
    fn create(&self, kind: &str, label: &str) {
        let n = self.name.text().trim().to_string(); let name = if n.is_empty() { label.to_string() } else { n }; self.name.set_text("");
        let (me, c, k) = (self.clone(), Config::load(), kind.to_string());
        bg(move || Api::new(&c.server, &c.token).doc_create(&k, &name), move |r| match r { Ok(id) => me.open(&id), Err(e) => me.msg.set_label(&e.to_string()) });
    }
    fn versions(&self, ctx: &Ctx) {
        let (me, c, id, ctx) = (self.clone(), Config::load(), ctx.ed.borrow().id.clone(), ctx.clone());
        bg(move || Api::new(&c.server, &c.token).doc_versions(&id), move |r| match r {
            Err(e) => ctx.status.set_label(&format!("{} (¿servidor 2.32 o superior?)", e)),
            Ok(v) if v.is_empty() => ctx.status.set_label("Aún no hay versiones anteriores"),
            Ok(v) => {
                let (w, b) = tools::modal(&me.win, "Restaurar versión"); b.append(&dim("Se guarda tu versión actual en el historial y se vuelve a la elegida."));
                for (ts, size) in v {
                    let (me2, ctx2, w2) = (me.clone(), ctx.clone(), w.clone()); let lb = btn(&format!("{} · {} KB", when(ts), size / 1024 + 1), "flat");
                    lb.connect_clicked(move |_| { w2.close(); let (m3, c3, id, cf) = (me2.clone(), ctx2.clone(), ctx2.ed.borrow().id.clone(), Config::load()); c3.ed.borrow_mut().dirty = false;
                        bg(move || { let a = Api::new(&cf.server, &cf.token); a.doc_restore(&id, ts)?; a.doc_get(&id) }, move |r| match r { Ok(d) => { c3.alive.set(false); m3.editor(&d); } Err(e) => c3.status.set_label(&e.to_string()) }); });
                    b.append(&lb);
                }
                let w3 = w.clone(); tools::buttons(&b, vec![("Cerrar", "flat", tools::cb(move || w3.close()))]); w.present();
            }
        });
    }
    fn editor(&self, d: &Value) {
        let Some(st) = self.st.borrow().clone() else { return };
        let kind = d["kind"].as_str().unwrap_or("text").to_string();
        let ed = Rc::new(RefCell::new(Ed { id: d["id"].as_str().unwrap_or("").into(), name: d["name"].as_str().unwrap_or("").into(), fmt: d["fmt"].as_str().unwrap_or("docx").into(), kind: kind.clone(), dirty: false, saving: false, get: None }));
        let status = dim("Listo · se guarda solo cada 30 s"); status.set_hexpand(true);
        let ctx = Ctx { win: self.win.clone(), ed: ed.clone(), status: status.clone(), st: st.clone(), alive: Rc::new(Cell::new(true)) };
        let mk: Rc<dyn Fn()> = { let c = ctx.clone(); Rc::new(move || c.mark()) };
        let (body, get) = match kind.as_str() { "sheet" => sheet_body(&ctx, d, mk), "slides" => slides_body(&ctx, d, mk), _ => text_body(d, mk) };
        ed.borrow_mut().get = Some(get);
        let head = hbox(8); head.add_css_class("ribbon"); head.set_margin_bottom(0);
        let back = btn("← Documentos", "flat"); head.append(&back);
        let badge = lbl(KINDS.iter().find(|k| k.0 == kind).map(|k| k.1).unwrap_or("")); badge.add_css_class("kbadge"); badge.add_css_class(&format!("k-{}", kind)); head.append(&badge);
        let ne = gtk::Entry::builder().text(ed.borrow().name.as_str()).width_chars(26).build();
        { let c = ctx.clone(); ne.connect_changed(move |e| { c.ed.borrow_mut().name = e.text().to_string(); c.mark(); }); } head.append(&ne); head.append(&status);
        let save = btn("Guardar", "suggested-action"); { let c = ctx.clone(); save.connect_clicked(move |_| c.save(None)); } head.append(&save);
        let pop = gtk::Popover::new(); let pv = vbox(4); pv.set_margin_top(8); pv.set_margin_bottom(8); pv.set_margin_start(8); pv.set_margin_end(8);
        for f in fmts(&st, &kind) { let row = hbox(4); row.append(&{ let l = lbl(&format!(".{}", f)); l.set_width_chars(7); l });
            let (c1, f1, p1) = (ctx.clone(), f.clone(), pop.clone()); let b1 = btn("Descargar", "flat"); b1.connect_clicked(move |_| { p1.popdown(); c1.export(&f1, false); }); row.append(&b1);
            let (c2, f2, p2) = (ctx.clone(), f.clone(), pop.clone()); let b2 = btn("Copia en el servidor", "flat"); b2.connect_clicked(move |_| { p2.popdown(); c2.export(&f2, true); }); row.append(&b2); pv.append(&row); }
        pop.set_child(Some(&pv)); head.append(&gtk::MenuButton::builder().label("Exportar").popover(&pop).build());
        { let (c, me) = (ctx.clone(), self.clone()); let b = btn("Versiones", "flat"); b.connect_clicked(move |_| me.versions(&c)); head.append(&b); }
        { let (c, me) = (ctx.clone(), self.clone()); let b = btn("Duplicar", "flat"); b.connect_clicked(move |_| { let (m2, id) = (me.clone(), c.ed.borrow().id.clone()); let st = c.status.clone();
            let then: Rc<dyn Fn()> = Rc::new(move || { let (st, id, cf) = (st.clone(), id.clone(), Config::load()); let _ = &m2; bg(move || Api::new(&cf.server, &cf.token).doc_duplicate(&id), move |r| st.set_label(&match r { Ok(_) => "Copia creada en tu lista de documentos".to_string(), Err(e) => e.to_string() })); }); c.save(Some(then)); }); head.append(&b); }
        let page = vbox(0); page.append(&head); page.append(&body); body.set_vexpand(true);
        if let Some(o) = self.stack.child_by_name("ed") { self.stack.remove(&o); }
        self.stack.add_named(&page, Some("ed")); self.stack.set_visible_child_name("ed");
        { let (c, s, me) = (ctx.clone(), self.stack.clone(), self.clone()); back.connect_clicked(move |_| {
            let (s2, c2, me2) = (s.clone(), c.clone(), me.clone());
            let leave: Rc<dyn Fn()> = Rc::new(move || { c2.alive.set(false); s2.set_visible_child_name("list"); let _ = &me2; });
            if c.ed.borrow().dirty { c.save(Some(leave)); } else { leave(); } }); }
        { let c = ctx.clone(); glib::timeout_add_seconds_local(30, move || { if !c.alive.get() { return glib::ControlFlow::Break } if c.ed.borrow().dirty { c.save(None); } glib::ControlFlow::Continue }); }
    }
}
pub(super) fn build_docs(win: &gtk::ApplicationWindow) -> gtk::Widget {
    let p = gtk::CssProvider::new(); p.load_from_data(CSS);
    if let Some(d) = gtk::gdk::Display::default() { gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION); }
    let (h, _, _) = hero("Documentos", "Texto, hojas de cálculo y presentaciones en tu servidor");
    let body = vbox(10); let msg = dim(""); body.append(&msg);
    let name = gtk::Entry::builder().placeholder_text("Nombre del documento").hexpand(true).build();
    let imp = gtk::Entry::builder().placeholder_text("Abrir archivo existente: ruta en tu carpeta (docx, odt, xlsx, ods, csv, txt…)").hexpand(true).build();
    let list = vbox(2);
    let sq = gtk::Entry::builder().placeholder_text("Buscar documento").hexpand(true).build();
    let l = L { all: Rc::new(RefCell::new(vec![])), q: sq.clone(), win: win.clone(), stack: gtk::Stack::new(), list: list.clone(), msg, st: Rc::new(RefCell::new(None)), name: name.clone(), imp: imp.clone() };
    let nc = card(Some("Nuevo documento")); let nr = hbox(8); nr.append(&name);
    for (k, t) in KINDS { let b = btn(t, ""); b.add_css_class("kbadge"); b.add_css_class(&format!("k-{}", k)); let me = l.clone(); b.connect_clicked(move |_| me.create(k, t)); nr.append(&b); }
    nc.append(&nr); let ir = hbox(8); ir.append(&imp); let ob = btn("Abrir", "");
    { let me = l.clone(); ob.connect_clicked(move |_| { let pth = me.imp.text().trim().to_string(); if pth.is_empty() { return } me.imp.set_text(""); let (m2, c) = (me.clone(), Config::load());
        bg(move || Api::new(&c.server, &c.token).doc_import(&pth), move |r| match r { Ok(id) => m2.open(&id), Err(e) => m2.msg.set_label(&e.to_string()) }); }); }
    ir.append(&ob); nc.append(&ir); body.append(&nc);
    let lc = card(Some("Tus documentos")); { let me = l.clone(); sq.connect_changed(move |_| me.filter()); } lc.append(&sq); lc.append(&list); body.append(&lc);
    let first = page(&h, &body);
    l.stack.add_named(&first, Some("list")); l.stack.set_visible_child_name("list");
    { let me = l.clone(); first.connect_map(move |_| me.load()); }
    l.stack.upcast()
}
