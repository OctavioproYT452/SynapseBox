//! Cliente de la API de SynapseBox (bloqueante: llamar desde hilos de fondo).
use reqwest::blocking::{Body, Client, RequestBuilder, Response};
use reqwest::Method;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum Fail { Auth, Api(u16, String), Io(String) }
impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self { Fail::Auth => write!(f, "La sesión ha caducado"), Fail::Api(_, m) => write!(f, "{}", m), Fail::Io(m) => write!(f, "{}", m) }
    }
}
impl From<std::io::Error> for Fail { fn from(e: std::io::Error) -> Self { Fail::Io(e.to_string()) } }
impl From<reqwest::Error> for Fail {
    fn from(e: reqwest::Error) -> Self {
        if e.is_connect() { Fail::Io("No se pudo conectar con el servidor".into()) } else if e.is_timeout() { Fail::Io("El servidor tardó demasiado en responder".into()) } else { Fail::Io(e.to_string()) }
    }
}
pub type R<T> = Result<T, Fail>;

#[derive(Clone, Debug, Default)]
pub struct Entry { pub name: String, pub path: String, pub is_dir: bool, pub size: i64, pub mtime: i64 }
#[derive(Clone, Debug)]
pub struct Remote { pub is_dir: bool, pub size: i64, pub mtime: i64 }
#[derive(Clone, Default, Debug)]
pub struct ServerInfo { pub version: String, pub api: i64, pub features: Vec<String> }
#[derive(Debug, Default)]
pub struct LoginRes { pub need2fa: bool, pub ticket: Option<String>, pub token: Option<String>, pub expires_at: i64, pub codes: Vec<String> }

pub struct Api { server: String, token: String, http: Client, ngrok: bool, info: Mutex<Option<(Instant, ServerInfo)>> }

/// Añade https:// o http:// si falta (http para IP y nombres de red local) y quita la barra final.
pub fn normalize(s: &str) -> Option<String> {
    let mut t = s.trim().trim_end_matches('/').to_string();
    if t.is_empty() { return None }
    if !t.contains("://") {
        let host = t.split(['/', ':']).next().unwrap_or("");
        let local = host == "localhost" || host.ends_with(".local") || host.parse::<std::net::Ipv4Addr>().is_ok() || !host.contains('.');
        t = format!("{}://{}", if local { "http" } else { "https" }, t);
    }
    if t.starts_with("http://") || t.starts_with("https://") { Some(t) } else { None }
}
pub fn is_ngrok(url: &str) -> bool { url.to_lowercase().contains("ngrok") }

fn client(ngrok: bool) -> Client {
    let ua = if ngrok { format!("SynapseBoxWindows/{} (desktop)", crate::config::VERSION) } else { format!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) SynapseBoxWindows/{}", crate::config::VERSION) };
    Client::builder().user_agent(ua).connect_timeout(Duration::from_secs(20)).timeout(None::<Duration>).build().expect("cliente HTTP")
}

/// ¿Hay un SynapseBox en esta dirección? Devuelve su versión.
pub fn probe(server: &str) -> Option<String> {
    let ng = is_ngrok(server);
    let c = Client::builder().user_agent("SynapseBoxWindows").connect_timeout(Duration::from_secs(6)).timeout(Duration::from_secs(8)).build().ok()?;
    let mut rb = c.get(format!("{}/api/health", server.trim_end_matches('/')));
    if ng { rb = rb.header("ngrok-skip-browser-warning", "true"); }
    let j: Value = serde_json::from_str(&rb.send().ok()?.text().ok()?).ok()?;
    if j["app"].as_str() == Some("SynapseBox") { Some(j["version"].as_str().unwrap_or("?").to_string()) } else if j["ok"].as_bool() == Some(true) { Some("?".into()) } else { None }
}

fn json_of(r: Response) -> R<Value> {
    let t = r.text()?;
    serde_json::from_str(&t).map_err(|_| Fail::Io("Respuesta no válida del servidor (¿es la dirección correcta?)".into()))
}
fn parse_login(j: &Value) -> LoginRes {
    LoginRes {
        need2fa: j["need2fa"].as_bool().unwrap_or(false), ticket: j["ticket"].as_str().map(String::from), token: j["token"].as_str().map(String::from),
        expires_at: j["expires_at"].as_i64().unwrap_or(0),
        codes: j["codes"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
    }
}

impl Api {
    pub fn new(server: &str, token: &str) -> Api {
        let ngrok = is_ngrok(server);
        Api { server: server.trim_end_matches('/').to_string(), token: token.to_string(), http: client(ngrok), ngrok, info: Mutex::new(None) }
    }
    fn rb(&self, m: Method, path: &str, auth: bool) -> RequestBuilder {
        let mut b = self.http.request(m, format!("{}/{}", self.server, path.trim_start_matches('/')));
        if auth && !self.token.is_empty() { b = b.header("Authorization", format!("Bearer {}", self.token)); }
        if self.ngrok { b = b.header("ngrok-skip-browser-warning", "true"); }
        b
    }
    fn check(&self, r: Response, auth: bool) -> R<Response> {
        let st = r.status();
        if st.as_u16() == 401 && auth { return Err(Fail::Auth) }
        if !st.is_success() {
            let t = r.text().unwrap_or_default();
            let m = serde_json::from_str::<Value>(&t).ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or_else(|| format!("Error {}", st.as_u16()));
            return Err(Fail::Api(st.as_u16(), m));
        }
        Ok(r)
    }
    fn send(&self, b: RequestBuilder, auth: bool) -> R<Response> { let r = b.send()?; self.check(r, auth) }
    fn post(&self, path: &str, body: &Value, auth: bool) -> R<Value> {
        json_of(self.send(self.rb(Method::POST, path, auth).header("Content-Type", "application/json").body(body.to_string()), auth)?)
    }

    // ---------- Cuenta ----------
    pub fn registration_open(&self) -> Option<bool> { json_of(self.send(self.rb(Method::GET, "api/session", false), false).ok()?).ok()?["registration"].as_bool() }
    pub fn login(&self, user: &str, pass: &str) -> R<LoginRes> {
        Ok(parse_login(&self.post("api/login", &json!({"username": user, "password": pass, "client": "windows", "device": crate::config::hostname()}), false)?))
    }
    pub fn login2fa(&self, ticket: &str, code: &str) -> R<LoginRes> {
        Ok(parse_login(&self.post("api/login/2fa", &json!({"ticket": ticket, "code": code, "client": "windows", "device": crate::config::hostname()}), false)?))
    }
    pub fn register(&self, user: &str, pass: &str, pass2: &str) -> R<LoginRes> {
        Ok(parse_login(&self.post("api/register", &json!({"username": user, "password": pass, "password2": pass2, "client": "windows", "device": crate::config::hostname()}), false)?))
    }
    pub fn renew(&self) -> R<i64> { Ok(self.post("api/session/renew", &json!({}), true)?["expires_at"].as_i64().unwrap_or(0)) }
    pub fn logout(&self) { let _ = self.post("api/logout", &json!({}), true); }
    /// (bytes usados, máximo en MB; -1 = sin límite)
    pub fn usage(&self) -> R<(i64, i64)> {
        let j = json_of(self.send(self.rb(Method::GET, "api/list", true).query(&[("path", "")]), true)?)?;
        Ok((j["usedBytes"].as_i64().unwrap_or(0), j["maxMB"].as_i64().unwrap_or(-1)))
    }

    // ---------- Funciones del servidor (2.25+) ----------
    pub fn server_info(&self) -> ServerInfo {
        if let Some((t, i)) = self.info.lock().unwrap().as_ref() { if t.elapsed() < Duration::from_secs(600) { return i.clone() } }
        let i = match self.send(self.rb(Method::GET, "api/client/info", !self.token.is_empty()), true).and_then(json_of) {
            Ok(j) => ServerInfo { version: j["version"].as_str().unwrap_or("").into(), api: j["api"].as_i64().unwrap_or(0),
                features: j["features"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() },
            Err(_) => ServerInfo::default(), // servidor antiguo o sin conexión: sin funciones extra
        };
        *self.info.lock().unwrap() = Some((Instant::now(), i.clone())); i
    }
    pub fn has(&self, feature: &str) -> bool { self.server_info().features.iter().any(|f| f == feature) }

    // ---------- Listados, sesiones y otras funciones (usadas por la terminal y la interfaz) ----------
    fn get(&self, path: &str, q: &[(&str, &str)]) -> R<Value> { json_of(self.send(self.rb(Method::GET, path, true).query(q), true)?) }
    fn entries(j: &Value) -> Vec<Entry> {
        j["items"].as_array().cloned().unwrap_or_default().iter().map(|o| Entry {
            name: o["name"].as_str().unwrap_or("").to_string(), path: o["path"].as_str().unwrap_or("").to_string(),
            is_dir: o["isDir"].as_bool().unwrap_or(false), size: o["size"].as_i64().unwrap_or(0), mtime: o["mtime"].as_i64().unwrap_or(0) }).collect()
    }
    /// Contenido de una carpeta (ruta vacía = raíz).
    pub fn list(&self, path: &str) -> R<Vec<Entry>> { Ok(Self::entries(&self.get("api/list", &[("path", path)])?)) }
    pub fn search(&self, q: &str) -> R<Vec<Entry>> { Ok(Self::entries(&self.get("api/search", &[("q", q)])?)) }
    /// Resultados de un filtro del servidor: `api/recent`, `api/by-type?type=…` (images, video, audio, docs, archives), `api/empty-folders` (2.26+).
    pub fn explore(&self, endpoint: &str, q: &[(&str, &str)]) -> R<Vec<Entry>> { Ok(Self::entries(&self.get(endpoint, q)?)) }
    pub fn rename(&self, path: &str, new_name: &str) -> R<()> { self.post("api/rename", &json!({"path": path, "newName": new_name}), true).map(|_| ()) }
    pub fn move_to(&self, path: &str, dest: &str) -> R<()> { self.post("api/move", &json!({"path": path, "dest": dest}), true).map(|_| ()) }
    pub fn copy_to(&self, path: &str, dest: &str) -> R<()> { self.post("api/copy", &json!({"path": path, "dest": dest}), true).map(|_| ()) }
    /// Crea un enlace público; devuelve la URL.
    pub fn share(&self, path: &str, days: u32, password: &str) -> R<String> {
        let mut b = json!({"path": path, "days": days}); if !password.is_empty() { b["password"] = json!(password); }
        Ok(self.post("api/share", &b, true)?["url"].as_str().unwrap_or("").to_string())
    }
    pub fn trash_list(&self) -> R<Vec<(String, String, i64)>> {
        let j = self.get("api/trash", &[])?;
        Ok(j["items"].as_array().cloned().unwrap_or_default().iter().map(|o| (o["id"].to_string().trim_matches('"').to_string(), o["path"].as_str().or(o["name"].as_str()).unwrap_or("").to_string(), o["size"].as_i64().unwrap_or(0))).collect())
    }
    pub fn trash_restore(&self, id: &str) -> R<String> { Ok(self.post("api/trash/restore", &json!({"id": id}), true)?["path"].as_str().unwrap_or("").to_string()) }
    pub fn trash_empty(&self) -> R<i64> { Ok(self.post("api/trash/empty", &json!({}), true)?["removed"].as_i64().unwrap_or(0)) }
    /// (id, es la actual, creada, ip, navegador/dispositivo)
    pub fn sessions(&self) -> R<Vec<(String, bool, i64, String, String)>> {
        let j = self.get("api/sessions", &[])?;
        Ok(j["sessions"].as_array().cloned().unwrap_or_default().iter().map(|o| (o["id"].as_str().unwrap_or("").to_string(), o["current"].as_bool().unwrap_or(false), o["created_at"].as_i64().unwrap_or(0), o["ip"].as_str().unwrap_or("").to_string(), o["ua"].as_str().unwrap_or("").to_string())).collect())
    }
    pub fn revoke_session(&self, id: &str) -> R<()> { self.post("api/sessions/revoke", &json!({"id": id}), true).map(|_| ()) }
    pub fn revoke_others(&self) -> R<()> { self.post("api/sessions/revoke", &json!({"others": true}), true).map(|_| ()) }
    pub fn change_password(&self, current: &str, next: &str, next2: &str) -> R<()> { self.post("api/password", &json!({"current": current, "next": next, "next2": next2}), true).map(|_| ()) }

    // ---------- Archivos ----------
    pub fn tree(&self, remote: &str) -> R<HashMap<String, Remote>> {
        let j = json_of(self.send(self.rb(Method::GET, "api/sync/tree", true).query(&[("path", remote)]), true)?)?;
        let mut out = HashMap::new();
        for o in j["items"].as_array().cloned().unwrap_or_default() {
            if let Some(p) = o["path"].as_str() { out.insert(p.to_string(), Remote { is_dir: o["isDir"].as_bool().unwrap_or(false), size: o["size"].as_i64().unwrap_or(0), mtime: o["mtime"].as_i64().unwrap_or(0) }); }
        }
        Ok(out)
    }
    pub fn mkdir(&self, parent: &str, name: &str) -> R<()> { self.post("api/mkdir", &json!({"path": parent, "name": name}), true).map(|_| ()) }
    pub fn delete(&self, path: &str) -> R<()> { self.post("api/delete", &json!({"path": path}), true).map(|_| ()) }
    pub fn mv(&self, from: &str, to: &str) -> R<()> { self.post("api/sync/move", &json!({"from": from, "to": to}), true).map(|_| ()) }
    /// Borra varias rutas a la papelera en una llamada; devuelve las que fallaron (ruta → motivo).
    pub fn delete_batch(&self, paths: &[String]) -> R<HashMap<String, String>> {
        let j = self.post("api/sync/delete-batch", &json!({"paths": paths}), true)?;
        let mut bad = HashMap::new();
        for o in j["results"].as_array().cloned().unwrap_or_default() {
            if o["ok"].as_bool() != Some(true) { bad.insert(o["path"].as_str().unwrap_or("").to_string(), o["error"].as_str().unwrap_or("error").to_string()); }
        }
        Ok(bad)
    }

    // ---------- Administración (solo cuentas de administrador; el servidor lo vuelve a comprobar en cada llamada) ----------
    pub fn is_admin(&self) -> bool { self.get("api/session", &[]).map(|j| j["admin"].as_bool().unwrap_or(false)).unwrap_or(false) }
    /// Usuarios: (nombre, es_admin, suspendido, bytes usados, cuota en MB; ≤0 = sin límite).
    pub fn admin_users(&self) -> R<Vec<(String, bool, bool, i64, f64)>> {
        let j = self.get("api/admin/users", &[])?;
        Ok(j["users"].as_array().cloned().unwrap_or_default().iter().map(|o| (
            o["username"].as_str().unwrap_or("").to_string(), o["is_admin"].as_i64().unwrap_or(0) == 1, o["suspended"].as_i64().unwrap_or(0) == 1,
            o["used_bytes"].as_i64().unwrap_or(0), o["max_space_mb"].as_f64().unwrap_or(-1.0))).collect())
    }
    /// Contenido de una carpeta de otro usuario (solo lectura). `path` vacío = raíz.
    pub fn admin_list(&self, user: &str, path: &str) -> R<Vec<Entry>> {
        let j = self.get("api/admin/files", &[("user", user), ("path", path)])?;
        let mut v = Self::entries(&j);
        for e in v.iter_mut() { e.path = crate::ops::join(path, &e.name); }
        Ok(v)
    }
    /// Descarga un archivo de otro usuario a `dest`.
    pub fn admin_download(&self, user: &str, path: &str, dest: &Path) -> R<()> {
        let mut r = self.send(self.rb(Method::GET, "api/admin/file", true).query(&[("user", user), ("path", path), ("dl", "1")]), true)?;
        let mut f = fs::File::create(dest)?;
        std::io::copy(&mut r, &mut f)?;
        Ok(())
    }
    /// Borra un archivo o carpeta de otro usuario (va a la papelera de ese usuario).
    pub fn admin_delete(&self, user: &str, path: &str) -> R<()> { self.post("api/admin/delete-file", &json!({"user": user, "path": path}), true).map(|_| ()) }

    /// Descarga a `dest`. Con `resume` y un servidor con `download-range`, continúa un archivo parcial existente.
    pub fn download(&self, remote: &str, dest: &Path, resume: bool) -> R<()> {
        let have = if resume && dest.exists() && self.has("download-range") { fs::metadata(dest)?.len() } else { 0 };
        let mut rb = self.rb(Method::GET, "api/download", true).query(&[("path", remote)]);
        if have > 0 { rb = rb.header("Range", format!("bytes={}-", have)); }
        let mut r = self.send(rb, true)?;
        let append = have > 0 && r.status().as_u16() == 206;
        let mut o = OpenOptions::new(); o.create(true).write(true); if append { o.append(true); } else { o.truncate(true); }
        let mut f = o.open(dest)?;
        std::io::copy(&mut r, &mut f)?;
        Ok(())
    }

    fn mtime_ms(f: &Path) -> i64 { fs::metadata(f).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0) }

    /// Subida simple: el cuerpo es el archivo; el servidor sobrescribe y fija la fecha.
    pub fn upload(&self, remote: &str, file: &Path) -> R<()> {
        let f = File::open(file)?; let len = f.metadata()?.len();
        let mt = Self::mtime_ms(file).to_string();
        let rb = self.rb(Method::PUT, "api/sync/file", true).query(&[("path", remote), ("mtime", mt.as_str())])
            .header("Content-Type", "application/octet-stream").body(Body::sized(f, len));
        self.send(rb, true).map(|_| ())
    }

    /// Subida por trozos que continúa si la conexión se corta; al final el servidor comprueba el SHA-256.
    pub fn upload_resumable(&self, remote: &str, file: &Path) -> R<()> {
        let size = fs::metadata(file)?.len();
        let init = self.post("api/sync/upload", &json!({"path": remote, "size": size, "mtime": Self::mtime_ms(file)}), true)?;
        let id = init["id"].as_str().ok_or_else(|| Fail::Io("Respuesta no válida del servidor".into()))?.to_string();
        let chunk = init["chunkMax"].as_u64().unwrap_or(4 << 20).min(4 << 20).max(64 * 1024);
        let (mut offset, mut fails) = (0u64, 0u32);
        while offset < size {
            let len = chunk.min(size - offset);
            let attempt = (|| -> R<u64> {
                let mut f = File::open(file)?; f.seek(SeekFrom::Start(offset))?;
                let rb = self.rb(Method::PATCH, &format!("api/sync/upload/{}", id), true).header("Upload-Offset", offset.to_string())
                    .header("Content-Type", "application/offset+octet-stream").body(Body::sized(f.take(len), len));
                Ok(json_of(self.send(rb, true)?)?["offset"].as_u64().unwrap_or(offset))
            })();
            match attempt {
                Ok(o) => { offset = o; fails = 0; }
                Err(Fail::Auth) => return Err(Fail::Auth),
                Err(e) => {
                    if let Fail::Api(c, _) = e { if (400..500).contains(&c) && c != 409 { return Err(e) } }
                    fails += 1; if fails > 5 { return Err(e) }
                    std::thread::sleep(Duration::from_millis(1500 * fails as u64));
                    // el servidor sabe cuánto recibió de verdad
                    if let Ok(r) = self.send(self.rb(Method::GET, &format!("api/sync/upload/{}", id), true), true).and_then(json_of) { offset = r["offset"].as_u64().unwrap_or(offset); }
                }
            }
        }
        let mut h = Sha256::new(); let mut f = File::open(file)?; let mut buf = vec![0u8; 64 * 1024];
        loop { let n = f.read(&mut buf)?; if n == 0 { break } h.update(&buf[..n]); }
        let sha: String = h.finalize().iter().map(|b| format!("{:02x}", b)).collect();
        self.post(&format!("api/sync/upload/{}/commit", id), &json!({"sha256": sha}), true).map(|_| ())
    }
}

// ---------- Paridad con Android 1.10.0: papelera completa, enlaces con límite, estadísticas, notas y actividad de la cuenta ----------
#[derive(Clone)] pub struct TrashItem { pub id: String, pub name: String, pub path: String, pub is_dir: bool, pub size: i64, pub deleted_at: i64 }
#[derive(Clone)] pub struct ShareLink { pub token: String, pub path: String, pub is_dir: bool, pub expires_at: i64, pub locked: bool, pub max_dl: i64, pub dl_count: i64, pub url: String, pub expired: bool }
#[derive(Clone, Default)] pub struct Stats { pub types: Vec<(String, i64, i64)>, pub dirs: Vec<(String, i64)>, pub old_count: i64, pub old_bytes: i64, pub partial: bool, pub scanned: i64 }
#[derive(Clone)] pub struct Note { pub id: i64, pub title: String, pub body: String, pub pinned: bool, pub updated_at: i64 }
#[derive(Clone)] pub struct LoginEntry { pub ts: i64, pub ip: String, pub ua: String, pub ok: bool }

/// ¿El servidor es demasiado antiguo para esta función? (404/405)
pub fn old_server(e: &Fail) -> bool { matches!(e, Fail::Api(404, _) | Fail::Api(405, _)) }
fn arr(j: &Value, k: &str) -> Vec<Value> { j[k].as_array().cloned().unwrap_or_default() }
fn s(o: &Value, k: &str) -> String { o[k].as_str().unwrap_or("").to_string() }

impl Api {
    /// (elementos, papelera activada, días de retención, bytes ocupados)
    pub fn trash_items(&self) -> R<(Vec<TrashItem>, bool, i64, i64)> {
        let j = self.get("api/trash", &[])?;
        let v = arr(&j, "items").iter().map(|o| TrashItem { id: o["id"].to_string().trim_matches('"').to_string(), name: s(o, "name"), path: s(o, "path"), is_dir: o["isDir"].as_bool().unwrap_or(false), size: o["size"].as_i64().unwrap_or(0), deleted_at: o["deleted_at"].as_i64().unwrap_or(0) }).collect();
        Ok((v, j["enabled"].as_bool().unwrap_or(true), j["days"].as_i64().unwrap_or(0), j["bytes"].as_i64().unwrap_or(0)))
    }
    pub fn trash_delete(&self, id: &str) -> R<()> { self.post("api/trash/delete", &json!({"id": id}), true).map(|_| ()) }

    pub fn shares(&self) -> R<Vec<ShareLink>> {
        let j = self.get("api/shares", &[])?;
        Ok(arr(&j, "shares").iter().map(|o| { let t = s(o, "token"); ShareLink { url: { let u = s(o, "url"); if u.is_empty() { format!("{}/s/{}", self.server, t) } else { u } }, token: t, path: s(o, "path"), is_dir: o["is_dir"].as_i64().unwrap_or(0) == 1,
            expires_at: o["expires_at"].as_i64().unwrap_or(0), locked: o["locked"].as_bool().unwrap_or(false), max_dl: o["max_dl"].as_i64().unwrap_or(0), dl_count: o["dl_count"].as_i64().unwrap_or(0), expired: o["expired"].as_bool().unwrap_or(false) } }).collect())
    }
    pub fn share_revoke(&self, token: &str) -> R<()> { self.post("api/share/revoke", &json!({"token": token}), true).map(|_| ()) }
    /// Cambia caducidad (días desde hoy, 0 = sin caducidad) y límite de descargas (0 = sin límite). Servidor 2.29+.
    pub fn share_update(&self, token: &str, days: i64, max_downloads: i64, reset_count: bool) -> R<()> {
        self.post("api/share/update", &json!({"token": token, "days": days, "max_downloads": max_downloads, "reset_count": reset_count}), true).map(|_| ())
    }
    pub fn share_ex(&self, path: &str, days: i64, password: &str, max_downloads: i64) -> R<String> {
        let mut b = json!({"path": path, "days": days, "max_downloads": max_downloads}); if !password.is_empty() { b["password"] = json!(password); }
        Ok(self.post("api/share", &b, true)?["url"].as_str().unwrap_or("").to_string())
    }

    pub fn stats(&self) -> R<Stats> {
        let j = self.get("api/stats", &[])?;
        Ok(Stats {
            types: arr(&j, "types").iter().map(|o| (s(o, "type"), o["count"].as_i64().unwrap_or(0), o["bytes"].as_i64().unwrap_or(0))).collect(),
            dirs: arr(&j, "dirs").iter().map(|o| (if o["path"].is_string() { s(o, "path") } else { s(o, "name") }, o["bytes"].as_i64().unwrap_or(0))).collect(),
            old_count: j["oldCount"].as_i64().unwrap_or(0), old_bytes: j["oldBytes"].as_i64().unwrap_or(0), partial: j["partial"].as_bool().unwrap_or(false), scanned: j["scanned"].as_i64().unwrap_or(0),
        })
    }

    pub fn notes(&self, q: &str) -> R<Vec<Note>> {
        let j = if q.trim().is_empty() { self.get("api/notes", &[])? } else { self.get("api/notes", &[("q", q.trim())])? };
        Ok(arr(&j, "notes").iter().map(|o| Note { id: o["id"].as_i64().unwrap_or(0), title: s(o, "title"), body: s(o, "body"), pinned: o["pinned"].as_bool().unwrap_or(false), updated_at: o["updated_at"].as_i64().unwrap_or(0) }).collect())
    }
    /// id = 0 crea una nota nueva.
    pub fn note_save(&self, id: i64, title: &str, body: &str, pinned: bool) -> R<()> {
        let b = json!({"title": title, "body": body, "pinned": pinned});
        self.post(&if id == 0 { "api/notes".to_string() } else { format!("api/notes/{}", id) }, &b, true).map(|_| ())
    }
    pub fn note_delete(&self, id: i64) -> R<()> { self.send(self.rb(Method::DELETE, &format!("api/notes/{}", id), true), true).map(|_| ()) }

    pub fn logins(&self) -> R<Vec<LoginEntry>> {
        let j = self.get("api/security/logins", &[])?;
        Ok(arr(&j, "items").iter().map(|o| LoginEntry { ts: o["ts"].as_i64().unwrap_or(0), ip: s(o, "ip"), ua: s(o, "ua"), ok: o["ok"].as_bool().unwrap_or(true) }).collect())
    }
}

// ---------- Documentos (servidor 2.30+ con LibreOffice; diseños y estilos desde 2.31) ----------
#[derive(Clone, Debug, Default)] pub struct DocInfo { pub id: String, pub name: String, pub kind: String, pub fmt: String, pub updated: i64 }
#[derive(Clone, Debug, Default)] pub struct Theme { pub id: String, pub name: String, pub bg: String, pub title: String, pub text: String, pub accent: String, pub font: String, pub deco: String }
#[derive(Clone, Debug, Default)] pub struct Geo { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub pt: f32, pub center: bool, pub bold: bool, pub bul: bool }
#[derive(Clone, Debug, Default)] pub struct SlideLayout { pub key: String, pub name: String, pub sec: bool, pub t: Geo, pub b: Option<Geo>, pub c: Option<Geo> }
#[derive(Clone, Debug, Default)] pub struct OfficeStatus { pub available: bool, pub formats: HashMap<String, Vec<String>>, pub themes: Vec<Theme>, pub layouts: Vec<SlideLayout> }

fn geo(o: &Value) -> Option<Geo> {
    if !o.is_object() { return None }
    let f = |k: &str| o[k].as_f64().unwrap_or(0.0) as f32;
    Some(Geo { x: f("x"), y: f("y"), w: f("w"), h: f("h"), pt: f("pt"), center: o["al"].as_str() == Some("c"), bold: o["b"].as_i64() == Some(1), bul: o["bul"].as_i64() == Some(1) })
}

impl Api {
    pub fn office_status(&self) -> R<OfficeStatus> {
        let j = self.get("api/office/status", &[])?;
        let mut formats = HashMap::new();
        for k in ["text", "sheet", "slides"] { formats.insert(k.to_string(), arr(&j["formats"], k).iter().filter_map(|x| x.as_str().map(String::from)).collect()); }
        let themes = arr(&j, "themes").iter().map(|o| Theme { id: s(o, "id"), name: s(o, "name"), bg: s(o, "bg"), title: s(o, "title"), text: s(o, "text"), accent: s(o, "accent"), font: s(o, "font"), deco: s(o, "deco") }).collect();
        let mut layouts = vec![];
        if let Some(m) = j["layouts"].as_object() { for (k, o) in m { layouts.push(SlideLayout { key: k.clone(), name: s(o, "name"), sec: o["sec"].as_i64() == Some(1) || o["sec"].as_bool() == Some(true), t: geo(&o["t"]).unwrap_or_default(), b: geo(&o["b"]), c: geo(&o["c"]) }); } }
        let order = ["title", "content", "two", "section"]; layouts.sort_by_key(|l| order.iter().position(|o| *o == l.key).unwrap_or(9));
        Ok(OfficeStatus { available: j["available"].as_bool().unwrap_or(false), formats, themes, layouts })
    }
    pub fn docs(&self) -> R<Vec<DocInfo>> {
        let j = self.get("api/office/docs", &[])?;
        Ok(arr(&j, "docs").iter().map(|o| DocInfo { id: s(o, "id"), name: s(o, "name"), kind: s(o, "kind"), fmt: s(o, "fmt"), updated: o["updated"].as_i64().unwrap_or(0) }).collect())
    }
    pub fn doc_create(&self, kind: &str, name: &str) -> R<String> { Ok(s(&self.post("api/office/docs", &json!({"kind": kind, "name": name}), true)?["doc"], "id")) }
    pub fn doc_get(&self, id: &str) -> R<Value> { Ok(self.get(&format!("api/office/docs/{}", id), &[])?["doc"].clone()) }
    /// Autoguardado: devuelve el nombre definitivo (el servidor lo hace único).
    pub fn doc_save(&self, id: &str, content: &Value, name: &str, fmt: &str) -> R<String> {
        let b = json!({"content": content, "name": name, "fmt": fmt});
        let r = json_of(self.send(self.rb(Method::PUT, &format!("api/office/docs/{}", id), true).header("Content-Type", "application/json").body(b.to_string()), true)?)?;
        Ok(r["name"].as_str().unwrap_or(name).to_string())
    }
    pub fn doc_duplicate(&self, id: &str) -> R<String> { Ok(s(&self.post(&format!("api/office/docs/{}/duplicate", id), &json!({}), true)?["doc"], "id")) }
    /// Versiones anteriores de un documento (servidor 2.32+): (marca de tiempo en ms, tamaño en bytes), de la más nueva a la más antigua.
    pub fn doc_versions(&self, id: &str) -> R<Vec<(i64, i64)>> {
        let j = self.get(&format!("api/office/docs/{}/versions", id), &[])?;
        Ok(arr(&j, "versions").iter().map(|o| (o["ts"].as_i64().unwrap_or(0), o["size"].as_i64().unwrap_or(0))).collect())
    }
    pub fn doc_restore(&self, id: &str, ts: i64) -> R<()> { self.post(&format!("api/office/docs/{}/versions/{}/restore", id, ts), &json!({}), true).map(|_| ()) }
    pub fn doc_delete(&self, id: &str) -> R<()> { self.send(self.rb(Method::DELETE, &format!("api/office/docs/{}", id), true), true).map(|_| ()) }
    pub fn doc_save_as(&self, id: &str, fmt: &str) -> R<String> { Ok(s(&self.post(&format!("api/office/docs/{}/save-as", id), &json!({"format": fmt}), true)?, "path")) }
    pub fn doc_import(&self, path: &str) -> R<String> { Ok(s(&self.post("api/office/import", &json!({"path": path}), true)?["doc"], "id")) }
    pub fn doc_export(&self, id: &str, fmt: &str, dest: &Path) -> R<()> {
        let mut r = self.send(self.rb(Method::GET, &format!("api/office/docs/{}/export", id), true).query(&[("format", fmt)]), true)?;
        let mut f = File::create(dest)?; std::io::copy(&mut r, &mut f)?; Ok(())
    }
}
