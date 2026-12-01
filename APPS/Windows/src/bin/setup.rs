//! SynapseBox-Setup.exe: el instalador de SynapseBox para Windows (programa principal).
//! Lleva dentro synapsebox.exe y sbox.exe, los instala en «Archivos de programa», crea accesos directos, añade «sbox» al PATH,
//! registra la desinstalación en «Aplicaciones» y, si lo pides, descarga e instala Node.js y Git desde internet.
//!   SynapseBox-Setup.exe                 asistente
//!   SynapseBox-Setup.exe --silent        instala/actualiza sin ventana (lo usa la actualización desde la app)
//!   uninstall.exe  (= --uninstall)       desinstalador
#![windows_subsystem = "windows"]
use eframe::egui::{self, Color32, RichText};
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use synapsebox_core::gui::{apply_theme, card, hero, load_icon, ACCENT, ACCENT_D, AMBER, GREEN, RED, SURFACE};

static APP: &[u8] = include_bytes!(env!("SB_APP_EXE"));
static CLI: &[u8] = include_bytes!(env!("SB_CLI_EXE"));
const VER: &str = env!("CARGO_PKG_VERSION");
const NO_WINDOW: u32 = 0x0800_0000;
const TASK: &str = "SynapseBoxSync";
const UNINSTALL_KEY: &str = r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\SynapseBox";

#[derive(Clone)]
struct Opts { dir: String, node: bool, git: bool, svc: bool, desktop: bool, launch: bool, purge: bool }
impl Opts {
    fn default_dir() -> String { format!(r"{}\SynapseBox", std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into())) }
    fn new() -> Self { Opts { dir: Self::default_dir(), node: true, git: true, svc: false, desktop: false, launch: false, purge: false } }
    fn args(&self, extra: &str) -> String {
        let mut s = format!("{} --dir \"{}\"", extra, self.dir.trim_end_matches('\\'));
        for (on, f) in [(self.node, "--node"), (self.git, "--git"), (self.svc, "--svc"), (self.desktop, "--desktop"), (self.launch, "--launch"), (self.purge, "--purge")] { if on { s.push(' '); s.push_str(f); } }
        s
    }
}
fn parse(args: &[String]) -> (Opts, Vec<String>) {
    let mut o = Opts::new(); o.node = false; o.git = false;
    let mut flags = vec![]; let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => { if let Some(d) = args.get(i + 1) { o.dir = d.trim_end_matches('\\').to_string(); i += 1; } }
            "--node" => o.node = true, "--git" => o.git = true, "--svc" => o.svc = true, "--desktop" => o.desktop = true,
            "--launch" => o.launch = true, "--purge" => o.purge = true,
            f => flags.push(f.to_string()),
        }
        i += 1;
    }
    (o, flags)
}

// ---------- utilidades ----------
fn run(cmd: &str, args: &[&str]) -> bool { Command::new(cmd).args(args).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(NO_WINDOW).status().map(|s| s.success()).unwrap_or(false) }
fn is_admin() -> bool { run("fltmc", &[]) }
fn q(s: &str) -> String { s.replace('\'', "''") }
/// Vuelve a lanzar este programa con permisos de administrador (aparece el aviso de Windows). true si se lanzó.
fn elevate(args: &str) -> bool {
    let Ok(me) = std::env::current_exe() else { return false };
    let ps = format!("Start-Process -FilePath '{}' -ArgumentList '{}' -Verb RunAs", q(&me.display().to_string()), args.replace('\'', "''"));
    Command::new("powershell").args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps]).creation_flags(NO_WINDOW).status().map(|s| s.success()).unwrap_or(false)
}
/// Ejecuta un script de PowerShell mostrando cada línea de salida.
fn ps(script: &str, log: &mut dyn FnMut(&str)) -> bool {
    let full = format!("$ErrorActionPreference='Continue'; $ProgressPreference='SilentlyContinue'; [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; [Console]::OutputEncoding=[Text.Encoding]::UTF8; try {{ & {{ {} }} 2>&1 | ForEach-Object {{ \"$_\" }} }} catch {{ \"ERROR: $($_.Exception.Message)\"; exit 1 }}", script);
    let Ok(mut ch) = Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &full]).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(NO_WINDOW).spawn() else { return false };
    if let Some(o) = ch.stdout.take() { for l in BufReader::new(o).lines().flatten() { let l = l.trim().to_string(); if !l.is_empty() { log(&l); } } }
    ch.wait().map(|s| s.success()).unwrap_or(false)
}
fn tool_version(cmd: &str) -> Option<String> {
    // el PATH de este proceso puede ser anterior a la instalación: se pide a PowerShell el PATH actual del sistema
    let s = format!("$env:Path=[Environment]::GetEnvironmentVariable('Path','Machine')+';'+[Environment]::GetEnvironmentVariable('Path','User'); & {} --version 2>$null", cmd);
    let o = Command::new("powershell").args(["-NoProfile", "-Command", &s]).creation_flags(NO_WINDOW).output().ok()?;
    let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
    if o.status.success() && !t.is_empty() { Some(t.lines().next().unwrap_or("").to_string()) } else { None }
}

const NODE_PS: &str = r#"
$env:Path=[Environment]::GetEnvironmentVariable('Path','Machine')+';'+[Environment]::GetEnvironmentVariable('Path','User')
if (Get-Command node -ErrorAction SilentlyContinue) { 'Node.js ya está instalado: ' + (node -v) } else {
  $ok = $false
  if (Get-Command winget -ErrorAction SilentlyContinue) {
    'Instalando Node.js (LTS) con winget...'
    winget install -e --id OpenJS.NodeJS.LTS --silent --accept-package-agreements --accept-source-agreements
    if ($LASTEXITCODE -eq 0) { $ok = $true } else { 'winget no pudo instalarlo; descargando el instalador oficial...' }
  }
  if (-not $ok) {
    $idx = Invoke-RestMethod 'https://nodejs.org/dist/index.json'
    $v = ($idx | Where-Object { $_.lts } | Select-Object -First 1).version
    $url = "https://nodejs.org/dist/$v/node-$v-x64.msi"
    $f = Join-Path $env:TEMP "node-$v-x64.msi"
    "Descargando $url"
    Invoke-WebRequest $url -OutFile $f -UseBasicParsing
    'Instalando Node.js...'
    $p = Start-Process msiexec.exe -ArgumentList "/i `"$f`" /qn /norestart" -Wait -PassThru
    Remove-Item $f -Force -ErrorAction SilentlyContinue
    if ($p.ExitCode -ne 0 -and $p.ExitCode -ne 3010) { throw "El instalador de Node.js devolvió el código $($p.ExitCode)" }
  }
  'Node.js instalado.'
}
"#;
const GIT_PS: &str = r#"
$env:Path=[Environment]::GetEnvironmentVariable('Path','Machine')+';'+[Environment]::GetEnvironmentVariable('Path','User')
if (Get-Command git -ErrorAction SilentlyContinue) { 'Git ya está instalado: ' + (git --version) } else {
  $ok = $false
  if (Get-Command winget -ErrorAction SilentlyContinue) {
    'Instalando Git con winget...'
    winget install -e --id Git.Git --silent --accept-package-agreements --accept-source-agreements
    if ($LASTEXITCODE -eq 0) { $ok = $true } else { 'winget no pudo instalarlo; descargando el instalador oficial...' }
  }
  if (-not $ok) {
    $rel = Invoke-RestMethod 'https://api.github.com/repos/git-for-windows/git/releases/latest' -Headers @{ 'User-Agent' = 'SynapseBox-Setup' }
    $a = $rel.assets | Where-Object { $_.name -match '^Git-.*-64-bit\.exe$' } | Select-Object -First 1
    if (-not $a) { throw 'No se encontró el instalador de Git para Windows' }
    $f = Join-Path $env:TEMP $a.name
    "Descargando $($a.name)"
    Invoke-WebRequest $a.browser_download_url -OutFile $f -UseBasicParsing
    'Instalando Git...'
    $p = Start-Process $f -ArgumentList '/VERYSILENT /NORESTART /NOCANCEL /SP-' -Wait -PassThru
    Remove-Item $f -Force -ErrorAction SilentlyContinue
    if ($p.ExitCode -ne 0) { throw "El instalador de Git devolvió el código $($p.ExitCode)" }
  }
  'Git instalado.'
}
"#;

// ---------- instalación ----------
fn put(dir: &Path, name: &str, data: &[u8]) -> Result<(), String> {
    let t = dir.join(name); let old = dir.join(format!("{}.old", name));
    let _ = std::fs::remove_file(&old);
    if t.exists() && std::fs::remove_file(&t).is_err() { std::fs::rename(&t, &old).map_err(|e| format!("No se pudo reemplazar {}: {}", name, e))?; }
    std::fs::write(&t, data).map_err(|e| format!("No se pudo escribir {}: {}", name, e))
}
fn install(o: &Opts, p: &mut dyn FnMut(f32, &str)) -> Result<(), String> {
    let dir = PathBuf::from(&o.dir);
    let svc_was_on = run("schtasks", &["/Query", "/TN", TASK]);
    p(0.04, "Cerrando SynapseBox si está abierto…");
    run("taskkill", &["/F", "/IM", "synapsebox.exe"]); run("taskkill", &["/F", "/IM", "sbox.exe"]);
    std::thread::sleep(std::time::Duration::from_millis(700));
    p(0.10, &format!("Copiando programas a {}", o.dir));
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear {}: {}", o.dir, e))?;
    put(&dir, "synapsebox.exe", APP)?; put(&dir, "sbox.exe", CLI)?;
    p(0.18, "synapsebox.exe y sbox.exe instalados");
    if let Ok(me) = std::env::current_exe() { if me.parent() != Some(dir.as_path()) { let _ = std::fs::remove_file(dir.join("uninstall.exe")); let _ = std::fs::copy(&me, dir.join("uninstall.exe")); } }
    let d = q(&o.dir);
    p(0.24, "Añadiendo «sbox» al PATH y creando accesos directos…");
    let script = format!(r#"
$d = '{d}'
$m = [Environment]::GetEnvironmentVariable('Path','Machine'); if (-not $m) {{ $m = '' }}
if (($m -split ';') -notcontains $d) {{ [Environment]::SetEnvironmentVariable('Path', ($m.TrimEnd(';') + ';' + $d).TrimStart(';'), 'Machine') }}
$ws = New-Object -ComObject WScript.Shell
$l = $ws.CreateShortcut((Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'SynapseBox.lnk'))
$l.TargetPath = Join-Path $d 'synapsebox.exe'; $l.WorkingDirectory = $d; $l.Description = 'SynapseBox'; $l.Save()
if ({desk}) {{ $l2 = $ws.CreateShortcut((Join-Path ([Environment]::GetFolderPath('CommonDesktopDirectory')) 'SynapseBox.lnk')); $l2.TargetPath = Join-Path $d 'synapsebox.exe'; $l2.WorkingDirectory = $d; $l2.Save() }}
"#, d = d, desk = if o.desktop { "$true" } else { "$false" });
    ps(&script, &mut |_| {});
    p(0.32, "Registrando en Aplicaciones y características…");
    let un = format!("\"{}\\uninstall.exe\" --uninstall --dir \"{}\"", o.dir, o.dir);
    let icon = format!("{}\\synapsebox.exe", o.dir);
    for (n, t, v) in [("DisplayName", "REG_SZ", "SynapseBox"), ("DisplayVersion", "REG_SZ", VER), ("Publisher", "REG_SZ", "SynapseBox"), ("InstallLocation", "REG_SZ", o.dir.as_str()),
        ("UninstallString", "REG_SZ", un.as_str()), ("DisplayIcon", "REG_SZ", icon.as_str()), ("NoModify", "REG_DWORD", "1"), ("NoRepair", "REG_DWORD", "1")] {
        run("reg", &["add", UNINSTALL_KEY, "/v", n, "/t", t, "/d", v, "/f"]);
    }
    if o.node { p(0.38, "Node.js: descargando e instalando (puede tardar unos minutos)…"); let ok = ps(NODE_PS, &mut |l| p(-1.0, l)); if !ok { return Err("No se pudo instalar Node.js (mira el registro). Puedes instalarlo desde https://nodejs.org".into()); } }
    if o.git { p(0.66, "Git: descargando e instalando (puede tardar unos minutos)…"); let ok = ps(GIT_PS, &mut |l| p(-1.0, l)); if !ok { return Err("No se pudo instalar Git (mira el registro). Puedes instalarlo desde https://git-scm.com".into()); } }
    if o.svc { p(0.92, "Activando la sincronización en segundo plano…"); run(&dir.join("sbox.exe").display().to_string(), &["service", "on"]); }
    else if svc_was_on { run("schtasks", &["/Run", "/TN", TASK]); }
    p(1.0, "Listo");
    Ok(())
}
fn uninstall(o: &Opts, p: &mut dyn FnMut(f32, &str)) -> Result<(), String> {
    let dir = PathBuf::from(&o.dir);
    p(0.1, "Desactivando la sincronización en segundo plano…");
    run("schtasks", &["/End", "/TN", TASK]); run("schtasks", &["/Delete", "/TN", TASK, "/F"]);
    run("taskkill", &["/F", "/IM", "synapsebox.exe"]); run("taskkill", &["/F", "/IM", "sbox.exe"]);
    std::thread::sleep(std::time::Duration::from_millis(700));
    p(0.4, "Quitando accesos directos y PATH…");
    let d = q(&o.dir);
    ps(&format!(r#"
$d = '{d}'
Remove-Item -Force (Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'SynapseBox.lnk') -ErrorAction SilentlyContinue
Remove-Item -Force (Join-Path ([Environment]::GetFolderPath('CommonDesktopDirectory')) 'SynapseBox.lnk') -ErrorAction SilentlyContinue
$m = [Environment]::GetEnvironmentVariable('Path','Machine')
if ($m) {{ [Environment]::SetEnvironmentVariable('Path', (($m -split ';' | Where-Object {{ $_ -and $_ -ne $d }}) -join ';'), 'Machine') }}
"#), &mut |_| {});
    run("reg", &["delete", UNINSTALL_KEY, "/f"]);
    p(0.7, "Borrando archivos…");
    let _ = std::fs::remove_dir_all(&dir);
    if o.purge {
        for v in ["APPDATA", "LOCALAPPDATA"] { if let Ok(b) = std::env::var(v) { let _ = std::fs::remove_dir_all(Path::new(&b).join("SynapseBox")); } }
    }
    p(1.0, "Desinstalado");
    Ok(())
}
fn launch_app(dir: &str) { let _ = Command::new("explorer").arg(format!("{}\\synapsebox.exe", dir)).spawn(); } // explorer lo abre sin permisos de administrador

// ---------- ventana ----------
enum Msg { Prog(f32, String), Done(Result<(), String>) }
#[derive(PartialEq, Clone, Copy)] enum Page { Welcome, Working, Done, Failed, Remove }
struct App { page: Page, o: Opts, existing: bool, node_v: Option<String>, git_v: Option<String>, prog: f32, status: String, log: Vec<String>, err: String, rx: Option<mpsc::Receiver<Msg>>, uninstall: bool, tmp_self: bool, probe: Option<mpsc::Receiver<(Option<String>, Option<String>)>> }
impl App {
    fn new(o: Opts, uninstall: bool, auto: bool, tmp: bool, ctx: &egui::Context) -> Self {
        let existing = Path::new(&o.dir).join("synapsebox.exe").exists();
        let (tx, rx) = mpsc::channel(); let c = ctx.clone();
        std::thread::spawn(move || { let _ = tx.send((tool_version("node"), tool_version("git"))); c.request_repaint(); });
        let mut a = App { page: if uninstall { Page::Remove } else { Page::Welcome }, o, existing, node_v: None, git_v: None, prog: 0.0, status: String::new(), log: vec![], err: String::new(), rx: None, uninstall, tmp_self: tmp, probe: Some(rx) };
        if auto { a.start(ctx); }
        a
    }
    fn start(&mut self, ctx: &egui::Context) {
        if !is_admin() {
            let extra = if self.uninstall { if self.tmp_self { "--uninstall --auto --tmp" } else { "--uninstall --auto" } } else { "--auto" };
            if elevate(&self.o.args(extra)) { std::process::exit(0); }
            self.err = "Hace falta el permiso de administrador para continuar.".into(); self.page = Page::Failed; return;
        }
        self.page = Page::Working; self.prog = 0.0; self.log.clear();
        let (tx, rx) = mpsc::channel(); self.rx = Some(rx);
        let o = self.o.clone(); let un = self.uninstall; let c = ctx.clone();
        std::thread::spawn(move || {
            let mut f = |p: f32, s: &str| { let _ = tx.send(Msg::Prog(p, s.to_string())); c.request_repaint(); };
            let r = if un { uninstall(&o, &mut f) } else { install(&o, &mut f) };
            let _ = tx.send(Msg::Done(r)); c.request_repaint();
        });
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        if let Some(rx) = &self.probe { if let Ok((n, g)) = rx.try_recv() { self.node_v = n; self.git_v = g; self.probe = None; } }
        let mut msgs = vec![]; if let Some(rx) = &self.rx { while let Ok(m) = rx.try_recv() { msgs.push(m); } }
        for m in msgs { match m {
            Msg::Prog(p, s) => { if p >= 0.0 { self.prog = p; self.status = s.clone(); } self.log.push(s); }
            Msg::Done(Ok(())) => { self.page = Page::Done; if self.o.launch && !self.uninstall { launch_app(&self.o.dir); } if self.uninstall { self.cleanup_self(); } }
            Msg::Done(Err(e)) => { self.err = e; self.page = Page::Failed; }
        } }
        egui::CentralPanel::default().frame(egui::Frame::none().fill(SURFACE)).show(ctx, |ui| {
            let sub = match self.page { Page::Remove => "Desinstalar", _ if self.existing => "Actualizar", _ => "Instalador" };
            hero(ui, "SynapseBox", &format!("{} · versión {}", sub, VER));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| { ui.add_space(4.0); self.body(ui, ctx); });
        });
    }
}
impl App {
    fn cleanup_self(&self) {
        if let Ok(me) = std::env::current_exe() { if self.tmp_self {
            let _ = Command::new("cmd").args(["/C", &format!("ping 127.0.0.1 -n 4 >nul & del /f /q \"{}\"", me.display())]).creation_flags(NO_WINDOW).spawn();
        } }
    }
    fn tool_row(&self, ui: &mut egui::Ui, name: &str, v: &Option<String>, want: &mut bool) {
        ui.horizontal(|ui| {
            match v { Some(x) => { ui.colored_label(GREEN, "Instalado:"); ui.label(format!("{} ({})", name, x)); *want = false; }
                None => { ui.checkbox(want, format!("Descargar e instalar {} desde internet", name)); } }
        });
    }
    fn body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        match self.page {
            Page::Welcome => {
                card(ui, "Se instalará", |ui| {
                    ui.label(RichText::new("synapsebox.exe").strong()); ui.label(RichText::new("La ventana de SynapseBox: archivos, sincronización de carpetas y administración.").color(ui.visuals().weak_text_color()));
                    ui.add_space(4.0);
                    ui.label(RichText::new("sbox.exe").strong()); ui.label(RichText::new("La línea de órdenes (escribe «sbox help» en una terminal nueva).").color(ui.visuals().weak_text_color()));
                });
                card(ui, "Programas necesarios para alojar el servidor", |ui| {
                    ui.label(RichText::new("Para instalar el servidor SynapseBox en este equipo hacen falta Node.js y Git.").color(ui.visuals().weak_text_color()));
                    let (nv, gv) = (self.node_v.clone(), self.git_v.clone());
                    let mut n = self.o.node; let mut g = self.o.git;
                    if nv.is_none() && self.probe.is_some() { ui.label("Comprobando lo que ya tienes instalado…"); }
                    else { self.tool_row(ui, "Node.js (LTS)", &nv, &mut n); self.tool_row(ui, "Git", &gv, &mut g); }
                    self.o.node = n && nv.is_none(); self.o.git = g && gv.is_none();
                });
                card(ui, "Opciones", |ui| {
                    ui.checkbox(&mut self.o.svc, "Sincronizar en segundo plano al iniciar sesión");
                    ui.checkbox(&mut self.o.desktop, "Crear un acceso directo en el escritorio");
                    ui.checkbox(&mut self.o.launch, "Abrir SynapseBox al terminar");
                    ui.add_space(4.0);
                    ui.label("Carpeta de instalación");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.o.dir).desired_width(ui.available_width() - 110.0));
                        if ui.button("Examinar…").clicked() { if let Some(p) = rfd::FileDialog::new().set_title("Carpeta de instalación").pick_folder() { let s = p.display().to_string(); self.o.dir = if s.to_lowercase().ends_with("synapsebox") { s } else { format!("{}\\SynapseBox", s.trim_end_matches('\\')) }; } }
                    });
                });
                if !is_admin() { ui.label(RichText::new("Windows te pedirá permiso de administrador al instalar.").color(AMBER)); }
                ui.add_space(6.0);
                let txt = if self.existing { "Actualizar" } else { "Instalar" };
                if ui.add_sized([ui.available_width(), 46.0], egui::Button::new(RichText::new(txt).strong().size(17.0).color(Color32::WHITE)).fill(ACCENT_D)).clicked() { self.start(ctx); }
            }
            Page::Working => {
                card(ui, if self.uninstall { "Desinstalando" } else { "Instalando" }, |ui| {
                    ui.label(&self.status);
                    ui.add(egui::ProgressBar::new(self.prog).fill(ACCENT).animate(true).show_percentage());
                });
                card(ui, "Registro", |ui| { egui::ScrollArea::vertical().max_height(230.0).stick_to_bottom(true).show(ui, |ui| { for l in &self.log { ui.label(RichText::new(l).small().monospace()); } }); });
            }
            Page::Done => {
                card(ui, "", |ui| {
                    ui.colored_label(GREEN, RichText::new(if self.uninstall { "SynapseBox se ha desinstalado." } else { "SynapseBox está instalado." }).size(18.0).strong());
                    if !self.uninstall {
                        ui.add_space(4.0);
                        ui.label("Abre «SynapseBox» desde el menú Inicio, o en una terminal NUEVA escribe  sbox help.");
                        if self.o.node || self.o.git { ui.label("Node.js y Git se instalaron: abre una terminal nueva para que los reconozca."); }
                    }
                });
                ui.horizontal(|ui| {
                    if !self.uninstall && ui.add(egui::Button::new(RichText::new("Abrir SynapseBox").strong().color(Color32::WHITE)).fill(ACCENT_D)).clicked() { launch_app(&self.o.dir); ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                    if ui.button("Cerrar").clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                });
            }
            Page::Failed => {
                card(ui, "", |ui| { ui.colored_label(RED, RichText::new("No se pudo completar").size(18.0).strong()); ui.label(&self.err); });
                card(ui, "Registro", |ui| { egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| { for l in &self.log { ui.label(RichText::new(l).small().monospace()); } }); });
                ui.horizontal(|ui| { if ui.button("Volver").clicked() { self.page = if self.uninstall { Page::Remove } else { Page::Welcome }; } if ui.button("Cerrar").clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); } });
            }
            Page::Remove => {
                card(ui, "Desinstalar SynapseBox", |ui| {
                    ui.label(format!("Se quitarán los programas de {} y los accesos directos. Tus archivos sincronizados no se tocan. Node.js y Git se conservan.", self.o.dir));
                    ui.add_space(4.0);
                    ui.checkbox(&mut self.o.purge, "Borrar también mis ajustes y la sesión iniciada");
                });
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Desinstalar").strong().color(Color32::WHITE)).fill(RED)).clicked() { self.start(ctx); }
                    if ui.button("Cancelar").clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                });
            }
        }
    }
}

fn window(title: &str, h: f32) -> eframe::NativeOptions {
    let mut vp = egui::ViewportBuilder::default().with_inner_size([620.0, h]).with_min_inner_size([560.0, 480.0]).with_title(title);
    if let Some(i) = load_icon() { vp = vp.with_icon(i); }
    eframe::NativeOptions { viewport: vp, ..Default::default() }
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut o, flags) = parse(&args);
    let has = |f: &str| flags.iter().any(|x| x == f);
    let exe_name = std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase())).unwrap_or_default();
    let uninstall_mode = has("--uninstall") || exe_name == "uninstall.exe";
    if uninstall_mode {
        // el desinstalador no puede borrarse a sí mismo mientras corre: se copia a TEMP y se continúa desde allí
        let me = std::env::current_exe().unwrap_or_default();
        let in_dir = me.parent().map_or(false, |p| p.display().to_string().eq_ignore_ascii_case(&o.dir)) || me.parent().map_or(false, |p| p.join("synapsebox.exe").exists());
        if in_dir {
            if let Some(p) = me.parent() { if o.dir == Opts::default_dir() && !args.iter().any(|a| a == "--dir") { o.dir = p.display().to_string(); } }
            let tmp = std::env::temp_dir().join("synapsebox-uninstall.exe");
            if std::fs::copy(&me, &tmp).is_ok() { let _ = Command::new(&tmp).args(["--uninstall", "--tmp"]).arg("--dir").arg(&o.dir).args(if has("--auto") { vec!["--auto"] } else { vec![] }).spawn(); return; }
        }
    }
    if has("--silent") && !uninstall_mode {
        if !is_admin() { if !elevate(&o.args("--silent")) { std::process::exit(1); } return; }
        let ok = install(&o, &mut |_, _| {}).is_ok();
        if ok && o.launch { launch_app(&o.dir); }
        std::process::exit(if ok { 0 } else { 1 });
    }
    let auto = has("--auto"); let tmp = has("--tmp");
    let h = if uninstall_mode { 420.0 } else { 700.0 };
    let _ = eframe::run_native(if uninstall_mode { "Desinstalar SynapseBox" } else { "Instalador de SynapseBox" }, window("SynapseBox", h), Box::new(move |cc| {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx);
        Ok(Box::new(App::new(o, uninstall_mode, auto, tmp, &cc.egui_ctx)))
    }));
}
