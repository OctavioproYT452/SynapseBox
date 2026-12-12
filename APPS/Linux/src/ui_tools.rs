//! Herramientas (paridad con Android 1.10.0): Papelera, Enlaces, Almacenamiento, Notas y Actividad de la cuenta.
use super::*;
use api::R;

thread_local! { pub(super) static TOOLS: RefCell<Option<Rc<dyn Fn(u8)>>> = RefCell::new(None); } // abrir una pestaña concreta desde los mosaicos de Inicio
const NAMES: [&str; 5] = ["Papelera", "Enlaces", "Almacenamiento", "Notas", "Actividad de la cuenta"];

fn when_local(ms: i64) -> String {
    if ms <= 0 { return "—".into() }
    glib::DateTime::from_unix_local(ms / 1000).ok().and_then(|d| d.format("%Y-%m-%d %H:%M").ok()).map(|s| s.to_string()).unwrap_or_default()
}
fn msg_of(e: &api::Fail, new: bool) -> String {
    match e { api::Fail::Auth => "La sesión ha caducado: vuelve a iniciar sesión.".into(), _ if new && api::old_server(e) => "Tu servidor es antiguo: esta función necesita SynapseBox 2.29 o superior.".into(), _ => e.to_string() }
}
/// Convierte una función en el tipo que usan las filas y los diálogos.
pub(super) fn cb(f: impl Fn() + 'static) -> Box<dyn Fn()> { Box::new(f) }
pub(super) fn modal(win: &gtk::ApplicationWindow, title: &str) -> (gtk::Window, gtk::Box) {
    let w = gtk::Window::builder().transient_for(win).modal(true).title(title).default_width(460).build();
    let b = vbox(8); b.set_margin_top(16); b.set_margin_bottom(16); b.set_margin_start(16); b.set_margin_end(16);
    w.set_child(Some(&b)); (w, b)
}
fn field(b: &gtk::Box, label: &str, val: &str, secret: bool) -> gtk::Entry {
    b.append(&dim(label)); let e = gtk::Entry::builder().text(val).build(); if secret { e.set_visibility(false); } b.append(&e); e
}
pub(super) fn buttons(b: &gtk::Box, items: Vec<(&str, &str, Box<dyn Fn()>)>) {
    let r = hbox(8); r.set_halign(gtk::Align::End); r.set_margin_top(6);
    for (t, style, f) in items { let x = btn(t, style); x.connect_clicked(move |_| f()); r.append(&x); }
    b.append(&r);
}
pub(super) fn confirm(win: &gtk::ApplicationWindow, text: &str, yes: impl Fn() + 'static) {
    let (w, b) = modal(win, "¿Seguro?"); b.append(&lbl(text));
    let (w1, w2) = (w.clone(), w.clone());
    buttons(&b, vec![("Cancelar", "flat", cb(move || w1.close())), ("Aceptar", "", cb(move || { yes(); w2.close(); }))]);
    w.present();
}

#[derive(Clone)]
struct T { win: gtk::ApplicationWindow, list: gtk::Box, top: gtk::Box, msg: gtk::Label, tab: Rc<Cell<u8>>, chips: Rc<Vec<gtk::Button>>, pend: Rc<RefCell<String>>, q: gtk::Entry }
impl T {
    fn clear(&self) { while let Some(c) = self.list.first_child() { self.list.remove(&c); } }
    fn finish(&self) { let p = std::mem::take(&mut *self.pend.borrow_mut()); self.msg.set_label(&p); }
    fn set(&self, i: u8) {
        self.tab.set(i);
        for (k, c) in self.chips.iter().enumerate() { if k as u8 == i { c.add_css_class("active") } else { c.remove_css_class("active") } }
        while let Some(c) = self.top.first_child() { self.top.remove(&c); }
        let me = self.clone();
        match i {
            1 => { let b = btn("Crear enlace", ""); b.connect_clicked(move |_| me.new_share()); self.top.append(&b); }
            3 => {
                let b = btn("Nueva nota", ""); { let me = me.clone(); b.connect_clicked(move |_| me.note_dialog(None)); } self.top.append(&b);
                self.q.set_visible(true); self.top.append(&self.q);
            }
            _ => {}
        }
        self.run();
    }
    /// Escribe en el recuadro de aviso una vez recargada la lista.
    fn act(&self, ok: &'static str, f: impl FnOnce(Api) -> R<String> + Send + 'static) {
        let c = Config::load(); let me = self.clone(); self.msg.set_label("Un momento…");
        bg(move || f(Api::new(&c.server, &c.token)), move |r| match r {
            Ok(s) => { *me.pend.borrow_mut() = if s.is_empty() { ok.to_string() } else { s }; me.run(); }
            Err(e) => me.msg.set_label(&msg_of(&e, true)),
        });
    }
    fn run(&self) {
        self.clear(); self.msg.set_label("Cargando…");
        let (c, me) = (Config::load(), self.clone());
        match self.tab.get() {
            0 => bg(move || Api::new(&c.server, &c.token).trash_items(), move |r| match r { Ok(v) => { me.finish(); me.show_trash(v) } Err(e) => me.msg.set_label(&msg_of(&e, false)) }),
            1 => bg(move || Api::new(&c.server, &c.token).shares(), move |r| match r { Ok(v) => { me.finish(); me.show_shares(v) } Err(e) => me.msg.set_label(&msg_of(&e, true)) }),
            2 => bg(move || Api::new(&c.server, &c.token).stats(), move |r| match r { Ok(v) => { me.finish(); me.show_stats(v) } Err(e) => me.msg.set_label(&msg_of(&e, false)) }),
            3 => { let q = self.q.text().to_string(); bg(move || Api::new(&c.server, &c.token).notes(&q), move |r| match r { Ok(v) => { me.finish(); me.show_notes(v) } Err(e) => me.msg.set_label(&msg_of(&e, true)) }) }
            _ => bg(move || Api::new(&c.server, &c.token).logins(), move |r| match r { Ok(v) => { me.finish(); me.show_logins(v) } Err(e) => me.msg.set_label(&msg_of(&e, true)) }),
        }
    }
    fn row(&self, title: &str, sub: &str, btns: Vec<(&str, Box<dyn Fn()>)>) {
        let r = hbox(8); r.set_margin_top(4); r.set_margin_bottom(4);
        let col = vbox(0); col.set_hexpand(true); col.append(&lbl(title)); if !sub.is_empty() { col.append(&dim(sub)); } r.append(&col);
        for (t, f) in btns { let b = btn(t, "flat"); b.set_valign(gtk::Align::Center); b.connect_clicked(move |_| f()); r.append(&b); }
        self.list.append(&r);
    }

    fn show_trash(&self, (items, enabled, days, bytes): (Vec<api::TrashItem>, bool, i64, i64)) {
        if !enabled { self.list.append(&dim("La papelera está desactivada en este servidor: los archivos se borran directamente.")); }
        if items.is_empty() { self.list.append(&dim("La papelera está vacía.")); return }
        let head = hbox(8); let info = dim(&format!("{} elemento(s) · {}{}", items.len(), fmt_bytes(bytes), if days > 0 { format!(" · se eliminan a los {} días", days) } else { String::new() })); info.set_hexpand(true); head.append(&info);
        let empty = btn("Vaciar papelera", "flat"); { let me = self.clone(); empty.connect_clicked(move |_| { let m2 = me.clone(); confirm(&me.win, "Se borrará todo para siempre.", move || m2.act("Papelera vaciada", |a| a.trash_empty().map(|_| String::new()))); }); }
        head.append(&empty); self.list.append(&head);
        for it in items {
            let (m1, m2, id1, id2) = (self.clone(), self.clone(), it.id.clone(), it.id.clone());
            self.row(&it.name, &format!("{} · {} · {}", if it.is_dir { "Carpeta".to_string() } else { fmt_bytes(it.size) }, when_local(it.deleted_at), it.path), vec![
                ("Restaurar", cb(move || { let id = id1.clone(); m1.act("Restaurado", move |a| a.trash_restore(&id).map(|p| format!("Restaurado en /{}", p.trim_start_matches('/')))); })),
                ("Eliminar", cb(move || { let (m3, id) = (m2.clone(), id2.clone()); confirm(&m2.win, "Se eliminará para siempre.", move || { let id = id.clone(); m3.act("Eliminado", move |a| a.trash_delete(&id).map(|_| String::new())); }); })),
            ]);
        }
    }

    fn new_share(&self) {
        let (w, b) = modal(&self.win, "Nuevo enlace");
        let p = field(&b, "Ruta (archivo o carpeta, p. ej. Documentos/informe.pdf)", "", false);
        let d = field(&b, "Caduca en (días, 0 = nunca)", "7", false); let m = field(&b, "Máximo de descargas (0 = sin límite)", "0", false); let pw = field(&b, "Contraseña (opcional)", "", true);
        let (me, w1, w2) = (self.clone(), w.clone(), w.clone());
        buttons(&b, vec![("Cancelar", "flat", cb(move || w1.close())), ("Crear y copiar", "", cb(move || {
            let path = p.text().trim().trim_matches('/').to_string(); if path.is_empty() { return }
            let (days, max, pass) = (d.text().trim().parse::<i64>().unwrap_or(0), m.text().trim().parse::<i64>().unwrap_or(0), pw.text().to_string());
            let clip = me.win.clipboard(); let me2 = me.clone(); let c = Config::load(); me.msg.set_label("Creando…");
            bg(move || Api::new(&c.server, &c.token).share_ex(&path, days, &pass, max), move |r| match r { Ok(u) => { clip.set_text(&u); *me2.pend.borrow_mut() = format!("Enlace creado y copiado: {}", u); me2.run(); } Err(e) => me2.msg.set_label(&msg_of(&e, true)) });
            w2.close();
        }))]);
        w.present();
    }
    fn edit_share(&self, s: api::ShareLink) {
        let (w, b) = modal(&self.win, "Editar enlace");
        let d0 = if s.expires_at > 0 { ((s.expires_at - config::now_ms()) / 86_400_000).max(1) } else { 0 };
        let d = field(&b, "Caduca en (días desde hoy, 0 = nunca)", &d0.to_string(), false); let m = field(&b, "Máximo de descargas (0 = sin límite)", &s.max_dl.to_string(), false);
        let (me, w1, w2, w3) = (self.clone(), w.clone(), w.clone(), w.clone()); let (t1, t2) = (s.token.clone(), s.token.clone());
        let (d2, m2, me2) = (d.clone(), m.clone(), self.clone());
        buttons(&b, vec![("Cancelar", "flat", cb(move || w1.close())),
            ("Reiniciar contador", "flat", cb(move || { let (days, max, t) = (d2.text().trim().parse::<i64>().unwrap_or(0), m2.text().trim().parse::<i64>().unwrap_or(0), t2.clone()); me2.act("Contador a cero", move |a| a.share_update(&t, days, max, true).map(|_| String::new())); w3.close(); })),
            ("Guardar", "", cb(move || { let (days, max, t) = (d.text().trim().parse::<i64>().unwrap_or(0), m.text().trim().parse::<i64>().unwrap_or(0), t1.clone()); me.act("Guardado", move |a| a.share_update(&t, days, max, false).map(|_| String::new())); w2.close(); }))]);
        w.present();
    }
    fn show_shares(&self, v: Vec<api::ShareLink>) {
        if v.is_empty() { self.list.append(&dim("No tienes enlaces compartidos.")); return }
        for s in v {
            let exp = if s.expired { "Caducado".to_string() } else if s.expires_at > 0 { format!("Caduca {}", when_local(s.expires_at)) } else { "Sin caducidad".into() };
            let dl = if s.max_dl > 0 { format!("{}/{} descargas", s.dl_count, s.max_dl) } else { format!("{} descargas", s.dl_count) };
            let (me1, me2, me3, s1, s2, s3, url) = (self.clone(), self.clone(), self.clone(), s.clone(), s.clone(), s.clone(), s.url.clone());
            self.row(s.path.rsplit('/').next().unwrap_or(&s.path), &format!("{} · {}{}", exp, dl, if s.locked { " · con contraseña" } else { "" }), vec![
                ("Copiar", cb(move || { me1.win.clipboard().set_text(&s1.url); me1.msg.set_label("Enlace copiado"); })),
                ("Abrir", cb(move || open(&url))),
                ("Editar", cb(move || me2.edit_share(s2.clone()))),
                ("Revocar", cb(move || { let (m, t) = (me3.clone(), s3.token.clone()); confirm(&me3.win, "El enlace dejará de funcionar.", move || { let t = t.clone(); m.act("Enlace revocado", move |a| a.share_revoke(&t).map(|_| String::new())); }); })),
            ]);
        }
    }

    fn bar(&self, parent: &gtk::Box, label: &str, frac: f64) {
        parent.append(&lbl(label)); let p = gtk::ProgressBar::new(); p.set_fraction(frac.clamp(0.01, 1.0)); p.set_show_text(false); p.set_margin_bottom(6); parent.append(&p);
    }
    fn show_stats(&self, s: api::Stats) {
        let total: i64 = s.types.iter().map(|t| t.2).sum::<i64>().max(1);
        let c1 = card(Some("Por tipo de archivo"));
        c1.append(&dim(&format!("{} en {} archivos{}", fmt_bytes(total), s.types.iter().map(|t| t.1).sum::<i64>(), if s.partial { " (análisis parcial: tienes muchísimos archivos)" } else { "" })));
        for (t, n, b) in &s.types { self.bar(&c1, &format!("{} · {} · {}", t, fmt_bytes(*b), n), *b as f64 / total as f64); }
        self.list.append(&c1);
        if !s.dirs.is_empty() {
            let mx = s.dirs.iter().map(|d| d.1).max().unwrap_or(1).max(1); let c2 = card(Some("Carpetas que más pesan"));
            for (p, b) in s.dirs.iter().take(8) { self.bar(&c2, &format!("{} · {}", p, fmt_bytes(*b)), *b as f64 / mx as f64); }
            self.list.append(&c2);
        }
        let c3 = card(Some("Archivos antiguos"));
        c3.append(&lbl(&if s.old_count > 0 { format!("{} archivo(s) sin tocar desde hace más de un año ocupan {}.", s.old_count, fmt_bytes(s.old_bytes)) } else { "No hay archivos sin tocar desde hace más de un año.".to_string() }));
        self.list.append(&c3);
    }

    fn note_dialog(&self, n: Option<api::Note>) {
        let (w, b) = modal(&self.win, if n.is_some() { "Editar nota" } else { "Nueva nota" });
        let (id, pinned) = n.as_ref().map(|n| (n.id, n.pinned)).unwrap_or((0, false));
        let t = field(&b, "Título", n.as_ref().map(|n| n.title.as_str()).unwrap_or(""), false);
        b.append(&dim("Texto"));
        let tv = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).build(); tv.buffer().set_text(n.as_ref().map(|n| n.body.as_str()).unwrap_or(""));
        let sw = gtk::ScrolledWindow::builder().child(&tv).min_content_height(220).build(); b.append(&sw);
        let (me, w1, w2, w3) = (self.clone(), w.clone(), w.clone(), w.clone()); let (t2, tv2, me2) = (t.clone(), tv.clone(), self.clone());
        let mut items: Vec<(&str, &str, Box<dyn Fn()>)> = vec![("Cancelar", "flat", cb(move || w1.close()))];
        if id != 0 { items.push(("Eliminar", "flat", cb(move || { let (m, w) = (me2.clone(), w3.clone()); confirm(&me2.win, "La nota se eliminará para siempre.", move || { m.act("Nota eliminada", move |a| a.note_delete(id).map(|_| String::new())); w.close(); }); }))); }
        items.push(("Guardar", "", cb(move || {
            let (title, body) = (t2.text().to_string(), tv2.buffer().text(&tv2.buffer().start_iter(), &tv2.buffer().end_iter(), false).to_string());
            me.act("Guardada", move |a| a.note_save(id, &title, &body, pinned).map(|_| String::new())); w2.close();
        })));
        buttons(&b, items); w.present();
    }
    fn show_notes(&self, v: Vec<api::Note>) {
        if v.is_empty() { self.list.append(&dim(if self.q.text().is_empty() { "Aún no tienes notas." } else { "Sin resultados." })); return }
        for n in v {
            let title = if n.title.is_empty() { n.body.lines().next().unwrap_or("").chars().take(60).collect::<String>() } else { n.title.clone() };
            let sub = format!("{}{}\n{}", if n.pinned { "Fijada · " } else { "" }, when_local(n.updated_at), n.body.replace('\n', " ").chars().take(120).collect::<String>());
            let (m1, m2, m3, n1, n2, n3) = (self.clone(), self.clone(), self.clone(), n.clone(), n.clone(), n.clone());
            self.row(&title, &sub, vec![
                ("Editar", cb(move || m1.note_dialog(Some(n1.clone())))),
                (if n.pinned { "Desfijar" } else { "Fijar" }, cb(move || { let n = n2.clone(); m2.act("Guardada", move |a| a.note_save(n.id, &n.title, &n.body, !n.pinned).map(|_| String::new())); })),
                ("Copiar", cb(move || { m3.win.clipboard().set_text(&n3.body); m3.msg.set_label("Texto copiado"); })),
            ]);
        }
    }

    fn show_logins(&self, v: Vec<api::LoginEntry>) {
        if v.is_empty() { self.list.append(&dim("Todavía no hay accesos registrados (solo se guardan desde que el servidor tiene la versión 2.29).")); return }
        let bad = v.iter().filter(|l| !l.ok).count();
        self.list.append(&lbl(&if bad > 0 { format!("{} intento(s) fallido(s) en este historial. Si no fuiste tú, cambia tu contraseña y cierra las otras sesiones (Cuenta).", bad) } else { "Todo parece normal.".to_string() }));
        for l in v { self.row(&format!("{} · {}", if l.ok { "Acceso correcto" } else { "Intento fallido" }, when_local(l.ts)), &format!("{} · {}", l.ip, if l.ua.is_empty() { "dispositivo desconocido" } else { l.ua.as_str() }), vec![]); }
    }
}

pub(super) fn build_tools(win: &gtk::ApplicationWindow) -> gtk::Widget {
    let (h, _, _) = hero("Herramientas", "Papelera, enlaces, almacenamiento, notas y actividad");
    let body = vbox(8);
    let chips_box = hbox(6); chips_box.set_halign(gtk::Align::Start);
    let chips: Rc<Vec<gtk::Button>> = Rc::new(NAMES.iter().map(|n| btn(n, "")).collect());
    for c in chips.iter() { chips_box.append(c); }
    let sw = gtk::ScrolledWindow::builder().child(&chips_box).vscrollbar_policy(gtk::PolicyType::Never).build(); body.append(&sw);
    let top = hbox(8); body.append(&top);
    let msg = dim(""); body.append(&msg);
    let list = vbox(2); let c = card(None); c.append(&list); body.append(&c);
    let q = gtk::Entry::builder().placeholder_text("Buscar en las notas").hexpand(true).build(); q.set_visible(false);
    let t = T { win: win.clone(), list, top, msg, tab: Rc::new(Cell::new(0)), chips: chips.clone(), pend: Rc::new(RefCell::new(String::new())), q: q.clone() };
    for (i, b) in chips.iter().enumerate() { let t = t.clone(); b.connect_clicked(move |_| t.set(i as u8)); }
    { let t = t.clone(); q.connect_activate(move |_| t.run()); }
    let opener: Rc<dyn Fn(u8)> = { let t = t.clone(); Rc::new(move |i| t.set(i)) };
    TOOLS.with(|x| *x.borrow_mut() = Some(opener));
    t.set(0);
    page(&h, &body)
}
