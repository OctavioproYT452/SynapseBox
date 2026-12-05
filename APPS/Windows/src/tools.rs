//! Herramientas (paridad con Android 1.10.0): Papelera, Enlaces, Almacenamiento, Notas y Actividad de la cuenta.
use crate::api::{self, Api, Fail, LoginEntry, Note, ShareLink, Stats, TrashItem, R};
use crate::gui::{ago, card, fmt_bytes, hero, note, open, ACCENT};
use crate::timefmt::datetime;
use eframe::egui::{self, RichText};
use std::sync::mpsc;

#[derive(PartialEq, Clone, Copy)]
pub enum Tab { Trash, Shares, Stats, Notes, Logins }
type TrashData = (Vec<TrashItem>, bool, i64, i64);
enum M { Trash(R<TrashData>), Shares(R<Vec<ShareLink>>), Stats(R<Stats>), Notes(R<Vec<Note>>), Logins(R<Vec<LoginEntry>>), Done(R<String>) }

pub struct Tools {
    pub tab: Tab, tx: mpsc::Sender<M>, rx: mpsc::Receiver<M>, busy: bool, msg: Option<(bool, String)>, loaded: [bool; 5],
    trash: Option<TrashData>, shares: Vec<ShareLink>, stats: Option<Stats>, notes: Vec<Note>, logins: Vec<LoginEntry>,
    q: String,
    nedit: Option<(i64, String, String, bool)>,           // nota abierta: id (0 = nueva), título, texto, fijada
    sedit: Option<(String, String, String)>,              // enlace en edición: token, días, máximo de descargas
    snew: Option<(String, String, String, String)>,       // enlace nuevo: ruta, días, máximo, contraseña
    confirm: Option<(String, String)>,                    // (acción, texto) pendiente de confirmar
}
fn idx(t: Tab) -> usize { match t { Tab::Trash => 0, Tab::Shares => 1, Tab::Stats => 2, Tab::Notes => 3, Tab::Logins => 4 } }
fn msg_of(e: &Fail, needs_new: bool) -> String {
    match e { Fail::Auth => "La sesión ha caducado: vuelve a iniciar sesión.".into(), _ if needs_new && api::old_server(e) => "Tu servidor es antiguo: esta función necesita SynapseBox 2.29 o superior.".into(), _ => e.to_string() }
}

impl Tools {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Tools { tab: Tab::Trash, tx, rx, busy: false, msg: None, loaded: [false; 5], trash: None, shares: vec![], stats: None, notes: vec![], logins: vec![], q: String::new(), nedit: None, sedit: None, snew: None, confirm: None }
    }
    pub fn open(&mut self, t: Tab) { self.tab = t; self.loaded = [false; 5]; self.msg = None; }
    fn go<T: Send + 'static>(&mut self, ctx: &egui::Context, srv: &str, tok: &str, work: impl FnOnce(Api) -> T + Send + 'static, wrap: impl FnOnce(T) -> M + Send + 'static) {
        self.busy = true; let (tx, c, a) = (self.tx.clone(), ctx.clone(), Api::new(srv, tok));
        std::thread::spawn(move || { let r = work(a); let _ = tx.send(wrap(r)); c.request_repaint(); });
    }
    fn load(&mut self, ctx: &egui::Context, srv: &str, tok: &str) {
        self.loaded[idx(self.tab)] = true;
        match self.tab {
            Tab::Trash => self.go(ctx, srv, tok, |a| a.trash_items(), M::Trash),
            Tab::Shares => self.go(ctx, srv, tok, |a| a.shares(), M::Shares),
            Tab::Stats => self.go(ctx, srv, tok, |a| a.stats(), M::Stats),
            Tab::Notes => { let q = self.q.clone(); self.go(ctx, srv, tok, move |a| a.notes(&q), M::Notes) }
            Tab::Logins => self.go(ctx, srv, tok, |a| a.logins(), M::Logins),
        }
    }
    /// Ejecuta una acción de escritura y recarga la pestaña al terminar.
    fn act(&mut self, ctx: &egui::Context, srv: &str, tok: &str, ok: &'static str, work: impl FnOnce(Api) -> R<String> + Send + 'static) {
        self.go(ctx, srv, tok, move |a| work(a).map(|s| if s.is_empty() { ok.to_string() } else { s }), M::Done);
    }
    fn poll(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            self.busy = false;
            match m {
                M::Trash(Ok(v)) => self.trash = Some(v), M::Shares(Ok(v)) => self.shares = v, M::Stats(Ok(v)) => self.stats = Some(v), M::Notes(Ok(v)) => self.notes = v, M::Logins(Ok(v)) => self.logins = v,
                M::Trash(Err(e)) | M::Stats(Err(e)) => self.msg = Some((false, msg_of(&e, false))),
                M::Shares(Err(e)) | M::Notes(Err(e)) | M::Logins(Err(e)) => self.msg = Some((false, msg_of(&e, true))),
                M::Done(Ok(t)) => { self.msg = Some((true, t)); self.loaded[idx(self.tab)] = false; }
                M::Done(Err(e)) => self.msg = Some((false, msg_of(&e, true))),
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, srv: &str, tok: &str) {
        self.poll();
        hero(ui, "Herramientas", "Papelera, enlaces, almacenamiento, notas y actividad");
        ui.horizontal_wrapped(|ui| {
            for (t, l) in [(Tab::Trash, "Papelera"), (Tab::Shares, "Enlaces"), (Tab::Stats, "Almacenamiento"), (Tab::Notes, "Notas"), (Tab::Logins, "Actividad de la cuenta")] {
                if ui.selectable_label(self.tab == t, l).clicked() && self.tab != t { self.open(t); }
            }
        });
        ui.add_space(6.0);
        if !self.loaded[idx(self.tab)] && !self.busy { self.load(ctx, srv, tok); }
        if self.busy { ui.horizontal(|ui| { ui.spinner(); ui.label("Cargando…"); }); }
        if let Some((ok, t)) = &self.msg { note(ui, if *ok { "ok" } else { "err" }, t); }
        match self.tab { Tab::Trash => self.trash_ui(ui, ctx, srv, tok), Tab::Shares => self.shares_ui(ui, ctx, srv, tok), Tab::Stats => self.stats_ui(ui), Tab::Notes => self.notes_ui(ui, ctx, srv, tok), Tab::Logins => self.logins_ui(ui) }
        self.dialogs(ctx, srv, tok);
    }

    fn trash_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, srv: &str, tok: &str) {
        let Some((items, enabled, days, bytes)) = self.trash.clone() else { return };
        let (mut restore, mut del): (Option<String>, Option<String>) = (None, None);
        card(ui, "Papelera del servidor", |ui| {
            if !enabled { ui.label("La papelera está desactivada en este servidor: los archivos se borran directamente."); }
            if items.is_empty() { ui.label("La papelera está vacía."); return }
            ui.horizontal(|ui| {
                ui.weak(format!("{} elemento(s) · {}{}", items.len(), fmt_bytes(bytes), if days > 0 { format!(" · se eliminan a los {} días", days) } else { String::new() }));
                if ui.button("Vaciar papelera").clicked() { self.confirm = Some(("empty".into(), "Se borrará todo para siempre.".into())); }
            });
            for it in &items {
                ui.horizontal(|ui| {
                    ui.label(&it.name); ui.weak(if it.is_dir { "Carpeta".to_string() } else { fmt_bytes(it.size) }); ui.weak(datetime(it.deleted_at)); ui.weak(&it.path);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Eliminar").clicked() { del = Some(it.id.clone()); }
                        if ui.small_button("Restaurar").clicked() { restore = Some(it.id.clone()); }
                    });
                });
            }
        });
        if let Some(id) = restore { self.act(ctx, srv, tok, "Restaurado", move |a| a.trash_restore(&id).map(|p| format!("Restaurado en /{}", p.trim_start_matches('/')))); }
        if let Some(id) = del { self.confirm = Some((format!("del:{}", id), "Se eliminará para siempre.".into())); }
    }

    fn shares_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, _srv: &str, _tok: &str) {
        if ui.button("Crear enlace").clicked() { self.snew = Some((String::new(), "7".into(), "0".into(), String::new())); }
        ui.add_space(6.0);
        let list = self.shares.clone();
        let (mut cp, mut ed, mut rv): (Option<String>, Option<ShareLink>, Option<String>) = (None, None, None);
        card(ui, &format!("Tus enlaces ({})", list.len()), |ui| {
            if list.is_empty() { ui.label("No tienes enlaces compartidos."); }
            for s in &list {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(s.path.rsplit('/').next().unwrap_or(&s.path)).strong());
                    ui.weak(if s.expired { "Caducado".to_string() } else if s.expires_at > 0 { format!("Caduca {}", datetime(s.expires_at)) } else { "Sin caducidad".into() });
                    ui.weak(if s.max_dl > 0 { format!("{}/{} descargas", s.dl_count, s.max_dl) } else { format!("{} descargas", s.dl_count) });
                    if s.locked { ui.weak("con contraseña"); }
                });
                ui.horizontal(|ui| {
                    if ui.small_button("Copiar enlace").clicked() { cp = Some(s.url.clone()); }
                    if ui.small_button("Abrir").clicked() { open(&s.url); }
                    if ui.small_button("Editar límites").clicked() { ed = Some(s.clone()); }
                    if ui.small_button("Revocar").clicked() { rv = Some(s.token.clone()); }
                });
                ui.separator();
            }
        });
        if let Some(u) = cp { ctx.copy_text(u); self.msg = Some((true, "Enlace copiado".into())); }
        if let Some(s) = ed { let d = if s.expires_at > 0 { (((s.expires_at - crate::config::now_ms()) / 86_400_000).max(1)).to_string() } else { "0".into() }; self.sedit = Some((s.token, d, s.max_dl.to_string())); }
        if let Some(t) = rv { self.confirm = Some((format!("revoke:{}", t), "El enlace dejará de funcionar.".into())); }
    }

    fn bar(ui: &mut egui::Ui, label: String, frac: f32) { ui.label(label); ui.add(egui::ProgressBar::new(frac.clamp(0.01, 1.0)).fill(ACCENT).desired_height(8.0)); ui.add_space(4.0); }
    fn stats_ui(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.stats.clone() else { return };
        let total: i64 = s.types.iter().map(|t| t.2).sum::<i64>().max(1);
        card(ui, "Por tipo de archivo", |ui| {
            ui.weak(format!("{} en {} archivos{}", fmt_bytes(total), s.types.iter().map(|t| t.1).sum::<i64>(), if s.partial { " (análisis parcial: tienes muchísimos archivos)" } else { "" }));
            for (t, n, b) in &s.types { Self::bar(ui, format!("{} · {} · {}", t, fmt_bytes(*b), n), *b as f32 / total as f32); }
        });
        if !s.dirs.is_empty() {
            let mx = s.dirs.iter().map(|d| d.1).max().unwrap_or(1).max(1);
            card(ui, "Carpetas que más pesan", |ui| { for (p, b) in s.dirs.iter().take(8) { Self::bar(ui, format!("{} · {}", p, fmt_bytes(*b)), *b as f32 / mx as f32); } });
        }
        card(ui, "Archivos antiguos", |ui| {
            ui.label(if s.old_count > 0 { format!("{} archivo(s) sin tocar desde hace más de un año ocupan {}.", s.old_count, fmt_bytes(s.old_bytes)) } else { "No hay archivos sin tocar desde hace más de un año.".into() });
        });
    }

    fn notes_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, srv: &str, tok: &str) {
        ui.horizontal(|ui| {
            if ui.button("Nueva nota").clicked() { self.nedit = Some((0, String::new(), String::new(), false)); }
            let r = ui.add(egui::TextEdit::singleline(&mut self.q).hint_text("Buscar en las notas").desired_width(260.0));
            if ui.button("Buscar").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) { self.loaded[idx(Tab::Notes)] = false; }
        });
        ui.add_space(6.0);
        let list = self.notes.clone(); let mut edit: Option<Note> = None; let mut cp: Option<String> = None; let mut pin: Option<Note> = None;
        card(ui, &format!("Notas ({})", list.len()), |ui| {
            if list.is_empty() { ui.label(if self.q.is_empty() { "Aún no tienes notas." } else { "Sin resultados." }); }
            for n in &list {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if n.title.is_empty() { n.body.lines().next().unwrap_or("").chars().take(60).collect::<String>() } else { n.title.clone() }).strong());
                    if n.pinned { ui.weak("Fijada"); } ui.weak(datetime(n.updated_at));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Copiar").clicked() { cp = Some(n.body.clone()); }
                        if ui.small_button(if n.pinned { "Desfijar" } else { "Fijar" }).clicked() { pin = Some(n.clone()); }
                        if ui.small_button("Editar").clicked() { edit = Some(n.clone()); }
                    });
                });
                ui.weak(n.body.replace('\n', " ").chars().take(140).collect::<String>());
                ui.separator();
            }
        });
        if let Some(n) = edit { self.nedit = Some((n.id, n.title, n.body, n.pinned)); }
        if let Some(t) = cp { ctx.copy_text(t); self.msg = Some((true, "Texto copiado".into())); }
        if let Some(n) = pin { self.act(ctx, srv, tok, "Guardada", move |a| a.note_save(n.id, &n.title, &n.body, !n.pinned).map(|_| String::new())); }
    }

    fn logins_ui(&mut self, ui: &mut egui::Ui) {
        let bad = self.logins.iter().filter(|l| !l.ok).count();
        card(ui, "Últimos accesos a tu cuenta", |ui| {
            if self.logins.is_empty() { ui.label("Todavía no hay accesos registrados (solo se guardan desde que el servidor tiene la versión 2.29)."); return }
            ui.label(if bad > 0 { format!("{} intento(s) fallido(s) en este historial. Si no fuiste tú, cambia tu contraseña y cierra las otras sesiones (Cuenta).", bad) } else { "Todo parece normal.".to_string() });
            for l in &self.logins {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(if l.ok { "Acceso correcto" } else { "Intento fallido" }).strong().color(if l.ok { egui::Color32::from_rgb(46, 160, 100) } else { egui::Color32::from_rgb(210, 70, 70) }));
                    ui.weak(datetime(l.ts)); ui.weak(ago(l.ts)); ui.weak(&l.ip); ui.weak(if l.ua.is_empty() { "dispositivo desconocido" } else { l.ua.as_str() });
                });
            }
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context, srv: &str, tok: &str) {
        // confirmaciones
        if let Some((a, t)) = self.confirm.clone() {
            let mut close = false; let mut yes = false;
            egui::Window::new("¿Seguro?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label(&t); ui.horizontal(|ui| { if ui.button("Cancelar").clicked() { close = true; } if ui.button("Aceptar").clicked() { yes = true; close = true; } });
            });
            if yes {
                if a == "empty" { self.act(ctx, srv, tok, "Papelera vaciada", |a| a.trash_empty().map(|_| String::new())); }
                else if let Some(id) = a.strip_prefix("del:") { let id = id.to_string(); self.act(ctx, srv, tok, "Eliminado", move |a| a.trash_delete(&id).map(|_| String::new())); }
                else if let Some(t) = a.strip_prefix("revoke:") { let t = t.to_string(); self.act(ctx, srv, tok, "Enlace revocado", move |a| a.share_revoke(&t).map(|_| String::new())); }
                else if let Some(id) = a.strip_prefix("note:") { if let Ok(id) = id.parse::<i64>() { self.act(ctx, srv, tok, "Nota eliminada", move |a| a.note_delete(id).map(|_| String::new())); self.nedit = None; } }
            }
            if close { self.confirm = None; }
        }
        // nota
        if let Some((id, mut title, mut body, pinned)) = self.nedit.clone() {
            let (mut save, mut cancel, mut del) = (false, false, false);
            egui::Window::new(if id == 0 { "Nueva nota" } else { "Editar nota" }).collapsible(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).default_width(480.0).show(ctx, |ui| {
                ui.add(egui::TextEdit::singleline(&mut title).hint_text("Título").desired_width(f32::INFINITY));
                ui.add(egui::TextEdit::multiline(&mut body).hint_text("Escribe aquí…").desired_rows(10).desired_width(f32::INFINITY));
                ui.horizontal(|ui| { if ui.button("Guardar").clicked() { save = true; } if ui.button("Cancelar").clicked() { cancel = true; } if id != 0 && ui.button("Eliminar").clicked() { del = true; } });
            });
            if save {
                let (t, b) = (title.clone(), body.clone());
                self.act(ctx, srv, tok, "Guardada", move |a| a.note_save(id, &t, &b, pinned).map(|_| String::new())); self.nedit = None;
            } else if del { self.confirm = Some((format!("note:{}", id), "La nota se eliminará para siempre.".into())); }
            else if cancel { self.nedit = None; } else { self.nedit = Some((id, title, body, pinned)); }
        }
        // editar enlace
        if let Some((token, mut days, mut max)) = self.sedit.clone() {
            let (mut save, mut reset, mut cancel) = (false, false, false);
            egui::Window::new("Editar enlace").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label("Caduca en (días desde hoy, 0 = nunca)"); ui.text_edit_singleline(&mut days);
                ui.label("Máximo de descargas (0 = sin límite)"); ui.text_edit_singleline(&mut max);
                ui.horizontal(|ui| { if ui.button("Guardar").clicked() { save = true; } if ui.button("Reiniciar contador").clicked() { reset = true; } if ui.button("Cancelar").clicked() { cancel = true; } });
            });
            if save || reset {
                let (d, m) = (days.trim().parse::<i64>().unwrap_or(0), max.trim().parse::<i64>().unwrap_or(0));
                self.act(ctx, srv, tok, if reset { "Contador a cero" } else { "Guardado" }, move |a| a.share_update(&token, d, m, reset).map(|_| String::new())); self.sedit = None;
            } else if cancel { self.sedit = None; } else { self.sedit = Some((token, days, max)); }
        }
        // enlace nuevo
        if let Some((mut path, mut days, mut max, mut pw)) = self.snew.clone() {
            let (mut ok, mut cancel) = (false, false);
            egui::Window::new("Nuevo enlace").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label("Ruta (archivo o carpeta, p. ej. Documentos/informe.pdf)"); ui.text_edit_singleline(&mut path);
                ui.label("Caduca en (días, 0 = nunca)"); ui.text_edit_singleline(&mut days);
                ui.label("Máximo de descargas (0 = sin límite)"); ui.text_edit_singleline(&mut max);
                ui.label("Contraseña (opcional)"); ui.add(egui::TextEdit::singleline(&mut pw).password(true));
                ui.horizontal(|ui| { if ui.button("Crear y copiar").clicked() { ok = true; } if ui.button("Cancelar").clicked() { cancel = true; } });
            });
            if ok && !path.trim().is_empty() {
                let (p, d, m, w) = (path.trim().trim_matches('/').to_string(), days.trim().parse::<i64>().unwrap_or(0), max.trim().parse::<i64>().unwrap_or(0), pw.clone());
                self.act(ctx, srv, tok, "Enlace creado", move |a| a.share_ex(&p, d, &w, m).map(|u| format!("Enlace creado: {}", u))); self.snew = None;
            } else if cancel { self.snew = None; } else { self.snew = Some((path, days, max, pw)); }
        }
    }
}
