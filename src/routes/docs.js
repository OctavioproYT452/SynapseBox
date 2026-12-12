// Editor de documentos (solo si el servidor tiene LibreOffice): texto, hojas de cálculo y presentaciones.
// Cada documento son dos archivos en <carpeta del usuario>/Documentos/.sbdocs/: <id>.json (solo los datos: nombre, tipo, formato… unos 200 bytes) y <id>.c (el contenido). Nada se mantiene en memoria entre peticiones: se lee y se envía directamente del archivo. Además, además, se genera el archivo real
// (docx, xlsx, pptx, pdf, odt…) en <carpeta del usuario>/Documentos/ con LibreOffice cada vez que se autoguarda (cada 30 s desde el panel).
const router = require("express").Router();
const fs = require("fs"), fsp = fs.promises, path = require("path"), crypto = require("crypto");
const { pipeline } = require("stream/promises");
const { TMP } = require("../config");
const { get, run, now } = require("../db");
const { wrap } = require("../lib/utils");
const { base, limitB, safe, fileOf } = require("../lib/paths");
const { need } = require("../middleware/auth");
const lo = require("./office");

const DIR = "Documentos", META = ".sbdocs", MAXJ = 5 * 1048576;
// Formatos de exportación: ext → [filtro de LibreOffice, tipo MIME]
const T = { // documentos de texto
  odt: ["odt:writer8", "application/vnd.oasis.opendocument.text"], docx: ["docx:MS Word 2007 XML", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"],
  doc: ["doc:MS Word 97", "application/msword"], rtf: ["rtf:Rich Text Format", "application/rtf"], txt: ["txt:Text", "text/plain"],
  html: ["html:XHTML Writer File", "text/html"], pdf: ["pdf:writer_pdf_Export", "application/pdf"], epub: ["epub:EPUB", "application/epub+zip"], fodt: ["fodt:OpenDocument Text Flat XML", "application/xml"]
};
const S = { // hojas de cálculo
  ods: ["ods:calc8", "application/vnd.oasis.opendocument.spreadsheet"], xlsx: ["xlsx:Calc MS Excel 2007 XML", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"],
  xls: ["xls:MS Excel 97", "application/vnd.ms-excel"], csv: ["csv:Text - txt - csv (StarCalc)", "text/csv"], html: ["html:HTML (StarCalc)", "text/html"],
  pdf: ["pdf:calc_pdf_Export", "application/pdf"], fods: ["fods:OpenDocument Spreadsheet Flat XML", "application/xml"]
};
const P = { // presentaciones
  odp: ["odp:impress8", "application/vnd.oasis.opendocument.presentation"], pptx: ["pptx:Impress MS PowerPoint 2007 XML", "application/vnd.openxmlformats-officedocument.presentationml.presentation"],
  ppt: ["ppt:MS PowerPoint 97", "application/vnd.ms-powerpoint"], pdf: ["pdf:impress_pdf_Export", "application/pdf"], png: ["png:impress_png_Export", "image/png"],
  jpg: ["jpg:impress_jpg_Export", "image/jpeg"], svg: ["svg:impress_svg_Export", "image/svg+xml"], html: ["html:impress_html_Export", "text/html"], fodp: ["fodp:OpenDocument Presentation Flat XML", "application/xml"]
};
const KINDS = { text: T, sheet: S, slides: P };
const DEF = { text: "docx", sheet: "xlsx", slides: "pptx" };
// Al abrir un archivo existente se decide el tipo por su extensión
const KIND_OF = { doc: "text", docx: "text", odt: "text", rtf: "text", txt: "text", html: "text", htm: "text", xls: "sheet", xlsx: "sheet", ods: "sheet", csv: "sheet", ppt: "slides", pptx: "slides", odp: "slides" };

const x = s => String(s ?? "").replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c])).replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, "");
const fname = n => String(n || "").replace(/[\/\\\0:*?"<>|\u0001-\u001f]/g, "_").replace(/^\.+/, "").trim().slice(0, 100) || "Sin título";
const dirs = u => { const r = path.join(base(u), DIR); return { dir: r, meta: path.join(r, META) }; };

// ---- HTML seguro para LibreOffice: sin scripts ni recursos externos (evita que el servidor descargue o lea nada) ----
function cleanHtml(h) {
  h = String(h || "").slice(0, MAXJ);
  h = h.replace(/<!--[\s\S]*?-->/g, "").replace(/<\/?(script|style|link|meta|base|iframe|frame|frameset|object|embed|applet|form|input|button|textarea|select|svg|math|video|audio|source|head|html|body|title)\b[^>]*>/gi, "");
  h = h.replace(/\son\w+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)/gi, "").replace(/url\s*\([^)]*\)/gi, "").replace(/@import/gi, "");
  h = h.replace(/<img\b[^>]*>/gi, t => { const m = /\ssrc\s*=\s*"(data:image\/(?:png|jpe?g|gif|webp);base64,[A-Za-z0-9+\/=]+)"/i.exec(t); return m ? `<img src="${m[1]}">` : ""; });
  h = h.replace(/\s(href|src|background|poster|xlink:href)\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)/gi, (t, a, v) => a.toLowerCase() === "href" && /^["']?(https?:|mailto:|#)/i.test(v) ? t : a.toLowerCase() === "src" && /^"data:image\//i.test(v) ? t : "");
  return h;
}
const htmlFile = (h, title) => `<!DOCTYPE html><html><head><meta charset="utf-8"><title>${x(title)}</title></head><body>${cleanHtml(h)}</body></html>`;

// ---- hoja de cálculo → ODS plano (.fods); las fórmulas del editor (=SUM(A1:B2), separador , o ;) pasan a la sintaxis de LibreOffice ----
const colN = n => { let s = ""; for (n++; n > 0; n = Math.floor((n - 1) / 26)) s = String.fromCharCode(65 + (n - 1) % 26) + s; return s; };
function formula(f) {
  let o = "", q = false;
  for (let i = 1; i < f.length; i++) { // convierte referencias A1 y rangos A1:B2 en [.A1] y [.A1:.B2], respetando textos entre comillas
    const c = f[i];
    if (c === '"') { q = !q; o += c; continue; }
    if (q) { o += c; continue; }
    const m = /^\$?([A-Za-z]{1,3})\$?(\d{1,6})(?::\$?([A-Za-z]{1,3})\$?(\d{1,6}))?(?![\w(])/.exec(f.slice(i));
    if (m && !/[A-Za-z0-9_.]/.test(f[i - 1] || "")) { o += m[3] ? `[.${m[1].toUpperCase()}${m[2]}:.${m[3].toUpperCase()}${m[4]}]` : `[.${m[1].toUpperCase()}${m[2]}]`; i += m[0].length - 1; continue; }
    o += c === "," ? ";" : c;
  }
  return "=" + o; // sin prefijo "of:" (requeriría declarar su espacio de nombres)
}
const HEX = /^#[0-9a-f]{6}$/i;
// Estilo de celda: {b,i,u (negrita, cursiva, subrayado), a (l|c|r), bg, fg}. Las hojas antiguas traían solo "bold": se aceptan igual.
function sheetFile(c) {
  const rows = Array.isArray(c?.rows) ? c.rows.slice(0, 2000) : [], styles = { ...(c?.styles || {}) };
  for (const k of c?.bold || []) styles[k] = { ...(styles[k] || {}), b: 1 };
  let nc = 1; for (const r of rows) if (Array.isArray(r)) nc = Math.max(nc, Math.min(r.length, 200));
  const names = new Map(), defs = [];
  const sty = s => { // un estilo de LibreOffice por cada combinación distinta
    if (!s || typeof s !== "object") return "";
    const bg = HEX.test(s.bg) ? s.bg : "", fg = HEX.test(s.fg) ? s.fg : "", a = { l: "start", c: "center", r: "end" }[s.a] || "";
    const key = [s.b ? 1 : 0, s.i ? 1 : 0, s.u ? 1 : 0, bg, fg, a].join("|"); if (key === "0|0|0|||") return "";
    if (!names.has(key)) { const n = "cs" + names.size; names.set(key, n);
      defs.push(`<style:style style:name="${n}" style:family="table-cell">${bg ? `<style:table-cell-properties fo:background-color="${bg}"/>` : ""}${a ? `<style:paragraph-properties fo:text-align="${a}"/>` : ""}<style:text-properties${s.b ? ' fo:font-weight="bold"' : ""}${s.i ? ' fo:font-style="italic"' : ""}${s.u ? ' style:text-underline-style="solid" style:text-underline-width="auto" style:text-underline-color="font-color"' : ""}${fg ? ` fo:color="${fg}"` : ""}/></style:style>`); }
    return ` table:style-name="${names.get(key)}"`;
  };
  let b = "";
  rows.forEach((r, ri) => {
    b += "<table:table-row>";
    for (let ci = 0; ci < nc; ci++) {
      const v = String((Array.isArray(r) ? r[ci] : "") ?? ""), st = sty(styles[ri + "," + ci]);
      if (!v) b += `<table:table-cell${st}/>`;
      else if (v[0] === "=" && v.length > 1) b += `<table:table-cell${st} table:formula="${x(formula(v))}"/>`;
      else if (/^-?\d+(\.\d+)?$/.test(v.trim())) b += `<table:table-cell${st} office:value-type="float" office:value="${v.trim()}"><text:p>${x(v)}</text:p></table:table-cell>`;
      else b += `<table:table-cell${st} office:value-type="string"><text:p>${x(v)}</text:p></table:table-cell>`;
    }
    b += "</table:table-row>";
  });
  return `<?xml version="1.0" encoding="UTF-8"?><office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.spreadsheet"><office:automatic-styles>${defs.join("")}</office:automatic-styles><office:body><office:spreadsheet><table:table table:name="Hoja1"><table:table-column table:number-columns-repeated="${nc}"/>${b || "<table:table-row><table:table-cell/></table:table-row>"}</table:table></office:spreadsheet></office:body></office:document>`;
}

// ---- presentación → ODP plano (.fodp). Diseños predeterminados (temas) y disposiciones; el navegador usa estos mismos datos para dibujar la vista previa ----
const THEMES = [
  { id: "clasico", name: "Clásico", bg: "#ffffff", title: "#1f3864", text: "#333333", accent: "#2f6fdb", font: "Arial", deco: "top" },
  { id: "oscuro", name: "Oscuro", bg: "#1e1e2e", title: "#ffffff", text: "#d6d6e0", accent: "#7c8cff", font: "Arial", deco: "left" },
  { id: "oceano", name: "Océano", bg: "#0b3c5d", title: "#ffffff", text: "#d9ecf7", accent: "#1ca3ec", font: "Verdana", deco: "bottom" },
  { id: "bosque", name: "Bosque", bg: "#f1f7ee", title: "#1d4d2b", text: "#2f3b2f", accent: "#3f9b4f", font: "Georgia", deco: "left" },
  { id: "atardecer", name: "Atardecer", bg: "#fff4e8", title: "#9a3412", text: "#4a3426", accent: "#f97316", font: "Trebuchet MS", deco: "top" },
  { id: "corporativo", name: "Corporativo", bg: "#ffffff", title: "#0f2a43", text: "#3d4a57", accent: "#0f2a43", font: "Arial", deco: "bottom" },
  { id: "minimal", name: "Minimalista", bg: "#fafafa", title: "#111111", text: "#444444", accent: "#111111", font: "Georgia", deco: "none" },
  { id: "pastel", name: "Pastel", bg: "#fdf2f8", title: "#9d174d", text: "#5b4350", accent: "#ec84b4", font: "Verdana", deco: "top" },
  { id: "neon", name: "Neón", bg: "#0a0a12", title: "#22e6ff", text: "#e5e5ef", accent: "#ff3df2", font: "Courier New", deco: "left" },
  { id: "papel", name: "Papel", bg: "#f6efe0", title: "#4a3520", text: "#4a4036", accent: "#b45f2a", font: "Georgia", deco: "bottom" },
];
// Geometría en cm (página de 28 × 15,75 cm): posición, tamaño, cuerpo en pt, alineación, negrita y si lleva viñetas
const LAYOUTS = {
  title: { name: "Portada", t: { x: 2, y: 4.6, w: 24, h: 3.4, pt: 44, al: "c", b: 1 }, b: { x: 3, y: 8.4, w: 22, h: 3, pt: 24, al: "c", b: 0, bul: 0 } },
  content: { name: "Título y contenido", t: { x: 1.4, y: 0.9, w: 25.2, h: 2.8, pt: 34, al: "l", b: 1 }, b: { x: 1.4, y: 4.2, w: 25.2, h: 10.2, pt: 22, al: "l", b: 0, bul: 1 } },
  two: { name: "Dos columnas", t: { x: 1.4, y: 0.9, w: 25.2, h: 2.8, pt: 34, al: "l", b: 1 }, b: { x: 1.4, y: 4.2, w: 12.3, h: 10.2, pt: 22, al: "l", b: 0, bul: 1 }, c: { x: 14.3, y: 4.2, w: 12.3, h: 10.2, pt: 22, al: "l", b: 0, bul: 1 } },
  section: { name: "Sección", sec: 1, t: { x: 2, y: 5.4, w: 24, h: 4.8, pt: 44, al: "c", b: 1 } },
};
const DECO = { top: [0, 0, 28, 0.6], left: [0, 0, 0.7, 15.75], bottom: [0, 15.1, 28, 0.65] };
const themeOf = c => THEMES.find(t => t.id === c?.theme) || THEMES[0];
function slidesFile(c) {
  const th = themeOf(c), sl = (Array.isArray(c?.slides) && c.slides.length ? c.slides : [{ title: "", body: "" }]).slice(0, 300);
  const st = new Map(), font = `fo:font-family="${x(th.font)}" style:font-name="${x(th.font)}"`; // un estilo de párrafo por combinación distinta
  const ps = (role, g) => { const k = `${role}${g.pt}${g.al}${g.b}`; if (!st.has(k)) st.set(k, `<style:style style:name="p${st.size}" style:family="paragraph"><style:paragraph-properties fo:text-align="${g.al === "c" ? "center" : "start"}"/><style:text-properties ${font} fo:font-size="${g.pt}pt"${g.b ? ' fo:font-weight="bold"' : ""} fo:color="${role === "w" ? "#ffffff" : role === "t" ? th.title : th.text}"/></style:style>`); return "p" + [...st.keys()].indexOf(k); };
  const frame = (g, paras, top) => `<draw:frame draw:style-name="${top ? "fb" : "fr"}" svg:width="${g.w}cm" svg:height="${g.h}cm" svg:x="${g.x}cm" svg:y="${g.y}cm"><draw:text-box>${paras}</draw:text-box></draw:frame>`;
  const text = (s, role, g) => { const ls = String(s || "").split(/\r?\n/).filter(l => l.trim()); return (ls.length ? ls : [""]).map(l => `<text:p text:style-name="${ps(role, g)}">${x(g.bul && l ? "• " + l.replace(/^\s*[-•*]\s*/, "") : l)}</text:p>`).join(""); };
  const pages = sl.map((s, i) => {
    const L = LAYOUTS[s.layout] || LAYOUTS[i === 0 ? "title" : "content"], sec = !!L.sec;
    let o = `<draw:page draw:name="Diapositiva${i + 1}" draw:style-name="${sec ? "dps" : "dp"}" draw:master-page-name="Master">`;
    const d = DECO[th.deco]; if (d && !sec) o += `<draw:rect draw:style-name="ac" svg:x="${d[0]}cm" svg:y="${d[1]}cm" svg:width="${d[2]}cm" svg:height="${d[3]}cm"/>`;
    o += frame(L.t, text(s.title, sec ? "w" : "t", L.t));
    if (L.b) o += frame(L.b, text(s.body, "x", L.b), L.b.bul);
    if (L.c) o += frame(L.c, text(s.body2, "x", L.c), 1);
    return o + "</draw:page>";
  }).join("");
  return `<?xml version="1.0" encoding="UTF-8"?><office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.presentation">` +
    `<office:automatic-styles><style:page-layout style:name="pl"><style:page-layout-properties fo:page-width="28cm" fo:page-height="15.75cm" fo:margin-top="0cm" fo:margin-bottom="0cm" fo:margin-left="0cm" fo:margin-right="0cm"/></style:page-layout>` +
    `<style:style style:name="dp" style:family="drawing-page"><style:drawing-page-properties draw:fill="solid" draw:fill-color="${th.bg}"/></style:style>` +
    `<style:style style:name="dps" style:family="drawing-page"><style:drawing-page-properties draw:fill="solid" draw:fill-color="${th.accent}"/></style:style>` +
    `<style:style style:name="fr" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="none" fo:padding="0.2cm" draw:textarea-vertical-align="middle"/></style:style>` +
    `<style:style style:name="fb" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="none" fo:padding="0.2cm" draw:textarea-vertical-align="top"/></style:style>` +
    `<style:style style:name="ac" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="solid" draw:fill-color="${th.accent}"/></style:style>` +
    [...st.values()].join("") + `</office:automatic-styles>` +
    `<office:master-styles><style:master-page style:name="Master" style:page-layout-name="pl"/></office:master-styles><office:body><office:presentation>${pages}</office:presentation></office:body></office:document>`;
}

// Archivo de entrada que entiende LibreOffice para cada tipo de documento
const source = d => d.kind === "sheet" ? { ext: "fods", data: sheetFile(d.content) } : d.kind === "slides" ? { ext: "fodp", data: slidesFile(d.content) } : { ext: "html", data: htmlFile(d.content?.html ?? d.content, d.name) };

// Convierte un archivo con LibreOffice y devuelve el Buffer del resultado
function sofficeFile(input, fmt, kind, infilter, sink) { // el resultado se entrega como ruta de archivo (sink), sin cargarlo entero en memoria
  const f = KINDS[kind]?.[fmt]; if (!f) throw Error("Formato no disponible");
  return lo.queue(async () => {
    const cmd = await lo.find(); if (!cmd) throw Error("LibreOffice no está instalado en el servidor");
    const work = path.join(TMP, "docs-" + crypto.randomBytes(6).toString("hex"));
    await fsp.mkdir(work, { recursive: true });
    try {
      const a = ["--headless", "--norestore", "--nologo", "--nofirststartwizard", "-env:UserInstallation=" + lo.profile()];
      if (infilter) a.push("--infilter=" + infilter);
      await lo.exec(cmd, [...a, "--convert-to", f[0], "--outdir", work, input], { timeout: 180000 });
      const out = (await fsp.readdir(work)).filter(n => n !== path.basename(input)); // png/html pueden crear varios archivos: se toma el principal
      const main = out.find(n => n.toLowerCase().endsWith("." + fmt)) || out[0];
      if (!main) throw Error("La conversión no produjo ningún archivo");
      return await sink(path.join(work, main));
    } finally { await fsp.rm(work, { recursive: true, force: true }); }
  });
}
const soffice = (input, fmt, kind, infilter) => sofficeFile(input, fmt, kind, infilter, p => fsp.readFile(p)); // para archivos pequeños que hay que analizar (importar)
// Convierte un documento y entrega el resultado como archivo temporal (sink lo copia o lo envía; después se borra). Sin caché en RAM.
async function convertTo(d, fmt, sink) {
  const s = source(d), work = path.join(TMP, "docs-in-" + crypto.randomBytes(6).toString("hex"));
  await fsp.mkdir(work, { recursive: true });
  try {
    const inp = path.join(work, "doc." + s.ext); await fsp.writeFile(inp, s.data); s.data = null;
    return await sofficeFile(inp, fmt, d.kind, s.ext === "html" ? "HTML (StarWriter)" : null, sink);
  } finally { await fsp.rm(work, { recursive: true, force: true }); }
}
const render = (d, fmt) => convertTo(d, fmt, p => fsp.readFile(p)); // solo para pruebas

// Escribe un archivo del usuario respetando su cuota y la contabilidad de espacio usado
function quota(u, delta) { const row = get("SELECT used_bytes FROM users WHERE id=?", u.id); if (delta > 0 && (row?.used_bytes || 0) + delta > limitB(u)) throw Error("No tienes espacio suficiente"); }
async function put(u, file, buf) { // buf: texto o Buffer
  const len = typeof buf === "string" ? Buffer.byteLength(buf) : buf.length, old = (await fsp.stat(file).catch(() => null))?.size || 0, delta = len - old;
  quota(u, delta);
  await fsp.mkdir(path.dirname(file), { recursive: true });
  const tmp = file + "." + crypto.randomBytes(4).toString("hex") + ".part"; await fsp.writeFile(tmp, buf); await fsp.rename(tmp, file);
  if (delta) run("UPDATE users SET used_bytes=MAX(0,used_bytes+?) WHERE id=?", delta, u.id);
}
async function putCopy(u, file, src) { // copia archivo → archivo (no pasa por la memoria)
  const len = (await fsp.stat(src)).size, old = (await fsp.stat(file).catch(() => null))?.size || 0, delta = len - old;
  quota(u, delta);
  await fsp.mkdir(path.dirname(file), { recursive: true });
  const tmp = file + "." + crypto.randomBytes(4).toString("hex") + ".part"; await fsp.copyFile(src, tmp); await fsp.rename(tmp, file);
  if (delta) run("UPDATE users SET used_bytes=MAX(0,used_bytes+?) WHERE id=?", delta, u.id);
}
async function drop(u, file) { const s = await fsp.stat(file).catch(() => null); if (!s) return; await fsp.rm(file, { force: true }); run("UPDATE users SET used_bytes=MAX(0,used_bytes-?) WHERE id=?", s.size, u.id); }

const idOk = id => /^[a-f0-9]{16}$/.test(String(id));
const metaFile = (u, id) => { if (!idOk(id)) throw Error("Documento no válido"); return path.join(dirs(u).meta, id + ".json"); };
const cfile = (u, id) => { if (!idOk(id)) throw Error("Documento no válido"); return path.join(dirs(u).meta, id + ".c"); };
const sha = t => crypto.createHash("sha1").update(t).digest("hex");
const notFound = () => Object.assign(Error("Documento no encontrado"), { status: 404 });
// Carga solo los datos del documento (pequeños). Los documentos de versiones anteriores (≤2.32) llevaban el contenido dentro: se separa una única vez.
async function load(u, id) {
  let m; try { m = JSON.parse(await fsp.readFile(metaFile(u, id), "utf8")); } catch { throw notFound(); }
  if (m.content !== undefined) { const t = JSON.stringify(m.content); await put(u, cfile(u, id), t); delete m.content; m.h = sha(t); await put(u, metaFile(u, id), JSON.stringify(m)); }
  return m;
}
async function readContent(u, id, kind) { try { return JSON.parse(await fsp.readFile(cfile(u, id), "utf8")); } catch { return empty(kind); } } // solo para convertir (LibreOffice necesita el contenido)
const saveMeta = (u, m) => put(u, metaFile(u, m.id), JSON.stringify(m));
async function saveDoc(u, d) { const t = JSON.stringify(d.content); await put(u, cfile(u, d.id), t); const { content, ...m } = d; m.h = sha(t); await saveMeta(u, m); d.h = m.h; }
const outFile = (u, d) => path.join(dirs(u).dir, d.name + "." + d.fmt);

// Generación del archivo real en Documentos/: agrupa los guardados seguidos (el último gana) y solo hace una conversión a la vez por documento
// Mientras alguien edita, el panel autoguarda cada pocos segundos: convertir con LibreOffice en cada guardado gastaría CPU y RAM sin necesidad.
// El archivo real se genera cuando se deja de editar (IDLE sin guardados) y, como mucho, cada MAXWAIT si se edita sin parar. Al crear, duplicar o importar sale enseguida.
const pend = new Map(), IDLE = 20000, MAXWAIT = 180000;
function schedule(u, id, fast) {
  const k = u.id + ":" + id, old = pend.get(k); clearTimeout(old?.t);
  const e = { first: old?.first || Date.now() };
  e.t = setTimeout(async () => {
    pend.delete(k);
    try { const d = await load(u, id); d.content = await readContent(u, id, d.kind); await convertTo(d, d.fmt, f => putCopy(u, outFile(u, d), f)); } catch (er) { console.error("Documentos: no se pudo generar el archivo de", id + ":", er.message); }
  }, fast ? 1500 : Math.max(0, Math.min(IDLE, e.first + MAXWAIT - Date.now())));
  pend.set(k, e);
}
// Un guardado a la vez por documento (evita que dos peticiones seguidas se pisen); el candado se borra al terminar
const locks = new Map();
async function locked(key, fn) {
  const prev = locks.get(key) || Promise.resolve(); let rel; const mine = new Promise(r => rel = r), tail = prev.then(() => mine); locks.set(key, tail);
  await prev; try { return await fn(); } finally { rel(); if (locks.get(key) === tail) locks.delete(key); }
}
// Limpieza de restos (conversiones interrumpidas) en la carpeta temporal: al arrancar y cada hora
async function sweep() { const cut = Date.now() - 3600000; for (const n of await fsp.readdir(TMP).catch(() => [])) if (n.startsWith("docs-")) { const p = path.join(TMP, n), st = await fsp.stat(p).catch(() => null); if (st && st.mtimeMs < cut) await fsp.rm(p, { recursive: true, force: true }).catch(() => { }); } }
// ---- Historial de versiones (2.32.0): una copia del contenido anterior como mucho cada 10 min, las 20 últimas ----
const VMAX = 20, VGAP = 600000, tsOk = t => /^\d{10,15}$/.test(String(t));
const vdir = (u, id) => { if (!idOk(id)) throw Error("Documento no válido"); return path.join(dirs(u).meta, "versions", id); };
const vlist = async (u, id) => (await fsp.readdir(vdir(u, id)).catch(() => [])).filter(n => /^\d+\.json$/.test(n)).map(n => +n.slice(0, -5)).sort((a, b) => b - a);
async function snapshot(u, d, force) { // copia del archivo de contenido (sin leerlo a memoria)
  const src = cfile(u, d.id); if (!(await fsp.stat(src).catch(() => null))) return;
  const ts = await vlist(u, d.id); if (!force && ts.length && now() - ts[0] < VGAP) return;
  let t = now(); if (ts.length && t <= ts[0]) t = ts[0] + 1;
  await putCopy(u, path.join(vdir(u, d.id), t + ".json"), src);
  for (const old of (await vlist(u, d.id)).slice(VMAX)) await drop(u, path.join(vdir(u, d.id), old + ".json"));
}
const brief = d => ({ id: d.id, name: d.name, kind: d.kind, fmt: d.fmt, updated: d.updated, created: d.created });
const unique = async (u, name, fmt) => { let n = name, i = 2; const taken = new Set((await list(u)).map(d => d.name)); while (taken.has(n)) n = name + " (" + i++ + ")"; return n; };
// Lista de documentos: se leen solo los archivos de datos (unos 200 bytes cada uno), nunca los contenidos, y no se guarda nada en memoria
async function list(u) {
  const dir = dirs(u).meta, out = [], names = (await fsp.readdir(dir).catch(() => [])).filter(n => /^[a-f0-9]{16}\.json$/.test(n));
  for (let i = 0; i < names.length; i += 16) await Promise.all(names.slice(i, i + 16).map(async n => {
    try { const f = path.join(dir, n); out.push(brief((await fsp.stat(f)).size > 4096 ? await load(u, n.slice(0, -5)) : JSON.parse(await fsp.readFile(f, "utf8")))); } catch { }
  }));
  return out.sort((a, b) => b.updated - a.updated);
}
const ready = (req, res, next) => lo.ready() ? next() : res.status(501).json({ error: "LibreOffice no está instalado en el servidor" });
const empty = k => k === "sheet" ? { rows: Array.from({ length: 60 }, () => Array(26).fill("")), styles: {} } : k === "slides" ? { theme: "clasico", slides: [{ layout: "title", title: "Título de la presentación", body: "Subtítulo" }, { layout: "content", title: "Título de la diapositiva", body: "Primer punto\nSegundo punto" }] } : { html: "<p><br></p>" };
const okContent = (k, c) => { if (!c || typeof c !== "object") throw Error("Contenido no válido"); const t = JSON.stringify(c); if (t.length > MAXJ) throw Error("El documento es demasiado grande"); if (k === "text" && typeof c.html !== "string") throw Error("Contenido no válido"); if (k === "sheet" && !Array.isArray(c.rows)) throw Error("Contenido no válido"); if (k === "slides" && !Array.isArray(c.slides)) throw Error("Contenido no válido"); return t; };
const dlHead = (res, name, fmt, kind, size) => res.set({ "Content-Type": KINDS[kind][fmt][1], "Content-Length": size, "Content-Disposition": "attachment; filename*=UTF-8''" + encodeURIComponent(name + "." + fmt), "X-Content-Type-Options": "nosniff", "Content-Security-Policy": "sandbox" });
async function sendFile(res, name, fmt, kind, file) { dlHead(res, name, fmt, kind, (await fsp.stat(file)).size); await pipeline(fs.createReadStream(file), res); } // directo del archivo al cliente

router.get("/api/office/status", need, wrap(async (req, res) => {
  await lo.find();
  res.json({ available: lo.ready(), formats: Object.fromEntries(Object.entries(KINDS).map(([k, v]) => [k, Object.keys(v).filter(f => !f.startsWith("fo"))])), defaults: DEF, folder: DIR, themes: THEMES, layouts: LAYOUTS });
}));
router.get("/api/office/docs", need, ready, wrap(async (req, res) => { // ?q= busca por nombre, ?kind= filtra por tipo
  const q = String(req.query.q || "").toLowerCase().trim(), kind = String(req.query.kind || "");
  res.json({ docs: (await list(req.user)).filter(d => (!q || d.name.toLowerCase().includes(q)) && (!kind || d.kind === kind)) });
}));
router.post("/api/office/docs", need, ready, wrap(async (req, res) => {
  const kind = KINDS[req.body.kind] ? req.body.kind : "text", fmt = KINDS[kind][req.body.fmt] ? req.body.fmt : DEF[kind];
  const id = crypto.randomBytes(8).toString("hex"), d = { id, kind, fmt, name: await unique(req.user, fname(req.body.name), fmt), content: empty(kind), created: now(), updated: now() };
  await saveDoc(req.user, d); schedule(req.user, id, true); res.json({ ok: true, doc: d });
}));
router.get("/api/office/docs/:id", need, ready, wrap(async (req, res) => { // el contenido se envía directamente del archivo, sin leerlo a memoria
  const m = await load(req.user, req.params.id), f = cfile(req.user, m.id), head = '{"doc":' + JSON.stringify(m).slice(0, -1) + ',"content":';
  res.set("Content-Type", "application/json; charset=utf-8");
  if (!(await fsp.stat(f).catch(() => null))) return res.send(head + JSON.stringify(empty(m.kind)) + "}}");
  res.write(head); await pipeline(fs.createReadStream(f), res, { end: false }); res.end("}}");
}));
router.put("/api/office/docs/:id", need, ready, wrap(async (req, res) => locked(req.user.id + ":" + req.params.id, async () => { // autoguardado
  const d = await load(req.user, req.params.id);
  if (req.body.content !== undefined) {
    const t = okContent(d.kind, req.body.content), h = sha(t);
    if (h !== d.h) { await snapshot(req.user, d); await put(req.user, cfile(req.user, d.id), t); d.h = h; } // si no cambió nada, no se toca el archivo
  }
  const oldOut = outFile(req.user, d);
  if (req.body.name !== undefined) { const n = fname(req.body.name); if (n !== d.name) { if ((await list(req.user)).some(o => o.id !== d.id && o.name === n)) throw Error("Ya existe un documento con ese nombre"); d.name = n; } }
  if (req.body.fmt !== undefined && KINDS[d.kind][req.body.fmt]) d.fmt = req.body.fmt;
  d.updated = now(); await saveMeta(req.user, d);
  if (outFile(req.user, d) !== oldOut) await drop(req.user, oldOut); // al renombrar o cambiar de formato no queda el archivo antiguo
  schedule(req.user, d.id); res.json({ ok: true, updated: d.updated, name: d.name, fmt: d.fmt });
})));
router.delete("/api/office/docs/:id", need, ready, wrap(async (req, res) => {
  const d = await load(req.user, req.params.id); clearTimeout(pend.get(req.user.id + ":" + d.id)?.t); pend.delete(req.user.id + ":" + d.id);
  await drop(req.user, outFile(req.user, d)); await drop(req.user, metaFile(req.user, d.id)); await drop(req.user, cfile(req.user, d.id));
  for (const t of await vlist(req.user, d.id)) await drop(req.user, path.join(vdir(req.user, d.id), t + ".json")); await fsp.rmdir(vdir(req.user, d.id)).catch(() => { });
  res.json({ ok: true });
}));
// Duplicar, historial de versiones y restaurar (2.32.0)
router.post("/api/office/docs/:id/duplicate", need, ready, wrap(async (req, res) => {
  const o = await load(req.user, req.params.id), id = crypto.randomBytes(8).toString("hex");
  const d = { id, kind: o.kind, fmt: o.fmt, name: await unique(req.user, fname(o.name + " (copia)"), o.fmt), h: o.h, created: now(), updated: now() };
  const src = cfile(req.user, o.id);
  if (await fsp.stat(src).catch(() => null)) await putCopy(req.user, cfile(req.user, id), src); else { const e = JSON.stringify(empty(o.kind)); await put(req.user, cfile(req.user, id), e); d.h = sha(e); }
  await saveMeta(req.user, d); schedule(req.user, id, true); res.json({ ok: true, doc: brief(d) });
}));
router.get("/api/office/docs/:id/versions", need, ready, wrap(async (req, res) => {
  await load(req.user, req.params.id); const out = [];
  for (const t of await vlist(req.user, req.params.id)) out.push({ ts: t, size: (await fsp.stat(path.join(vdir(req.user, req.params.id), t + ".json")).catch(() => ({ size: 0 }))).size });
  res.json({ versions: out });
}));
const vnorm = v => v && v.saved !== undefined && v.content !== undefined ? v : { content: v }; // versiones antiguas: {name, content, saved}; nuevas: el contenido tal cual
const vload = async (u, id, t) => { if (!tsOk(t)) throw Error("Versión no válida"); try { return JSON.parse(await fsp.readFile(path.join(vdir(u, id), t + ".json"), "utf8")); } catch { throw Object.assign(Error("Versión no encontrada"), { status: 404 }); } };
router.get("/api/office/docs/:id/versions/:ts", need, ready, wrap(async (req, res) => { await load(req.user, req.params.id); res.json({ version: vnorm(await vload(req.user, req.params.id, req.params.ts)) }); }));
router.post("/api/office/docs/:id/versions/:ts/restore", need, ready, wrap(async (req, res) => locked(req.user.id + ":" + req.params.id, async () => {
  const d = await load(req.user, req.params.id), c = vnorm(await vload(req.user, req.params.id, req.params.ts)).content;
  const t = okContent(d.kind, c); await snapshot(req.user, d, true); // lo actual no se pierde: pasa a ser una versión más
  await put(req.user, cfile(req.user, d.id), t); d.h = sha(t); d.updated = now(); await saveMeta(req.user, d); schedule(req.user, d.id); res.json({ ok: true, doc: { ...d, content: c } });
})));
// Descarga el documento en cualquier formato disponible para su tipo
router.get("/api/office/docs/:id/export", need, ready, wrap(async (req, res) => {
  const d = await load(req.user, req.params.id), fmt = String(req.query.format || "").toLowerCase();
  if (!KINDS[d.kind][fmt]) throw Error("Formato no disponible");
  if (fmt === d.fmt && !pend.has(req.user.id + ":" + d.id)) { // el archivo real ya está generado en Documentos/: se envía tal cual, sin convertir ni cargarlo
    const f = outFile(req.user, d), st = await fsp.stat(f).catch(() => null); if (st && st.mtimeMs >= d.updated) return sendFile(res, d.name, fmt, d.kind, f);
  }
  d.content = await readContent(req.user, d.id, d.kind); await convertTo(d, fmt, f => sendFile(res, d.name, fmt, d.kind, f));
}));
// Guarda una copia en Documentos/ en otro formato (queda en tu carpeta como cualquier archivo)
router.post("/api/office/docs/:id/save-as", need, ready, wrap(async (req, res) => {
  const d = await load(req.user, req.params.id), fmt = String(req.body.format || "").toLowerCase();
  if (!KINDS[d.kind][fmt]) throw Error("Formato no disponible");
  d.content = await readContent(req.user, d.id, d.kind); await convertTo(d, fmt, f => putCopy(req.user, path.join(dirs(req.user).dir, d.name + "." + fmt), f)); res.json({ ok: true, path: DIR + "/" + d.name + "." + fmt });
}));
// Abre un archivo de tu carpeta (docx, odt, rtf, txt, html, xlsx, ods, csv…) como documento editable
router.post("/api/office/import", need, ready, wrap(async (req, res) => {
  const f = fileOf(req), ext = path.extname(f).slice(1).toLowerCase(), kind = KIND_OF[ext];
  if (!kind || kind === "slides") throw Error("Solo se pueden abrir para editar documentos de texto y hojas de cálculo");
  const st = await fsp.stat(f); if (!st.isFile() || st.size > 20 * 1048576) throw Error("Archivo no válido o demasiado grande");
  const work = path.join(TMP, "docs-imp-" + crypto.randomBytes(6).toString("hex")); await fsp.mkdir(work, { recursive: true });
  try {
    const inp = path.join(work, "doc." + ext); await fsp.copyFile(f, inp);
    let content;
    if (kind === "text") { const h = (await soffice(inp, "html", "text")).toString("utf8"); content = { html: cleanHtml((/<body[^>]*>([\s\S]*)<\/body>/i.exec(h) || [0, h])[1]) || "<p><br></p>" }; }
    else {
      const csv = (await soffice(inp, "csv", "sheet")).toString("utf8"), rows = parseCsv(csv).slice(0, 2000);
      const w = Math.min(200, Math.max(26, ...rows.map(r => r.length))); content = { rows: rows.map(r => Array.from({ length: w }, (_, i) => r[i] ?? "")), styles: {} };
      while (content.rows.length < 60) content.rows.push(Array(w).fill(""));
    }
    const fmt = KINDS[kind][ext] ? ext : DEF[kind], id = crypto.randomBytes(8).toString("hex");
    const d = { id, kind, fmt, name: await unique(req.user, fname(path.basename(f, path.extname(f))), fmt), content, created: now(), updated: now() };
    await saveDoc(req.user, d); schedule(req.user, id, true); res.json({ ok: true, doc: brief(d) });
  } finally { await fsp.rm(work, { recursive: true, force: true }); }
}));
// Convierte cualquier documento de tu carpeta a otro formato y lo descarga, sin abrirlo en el editor
router.get("/api/office/convert", need, ready, wrap(async (req, res) => {
  const f = fileOf(req), ext = path.extname(f).slice(1).toLowerCase(), kind = KIND_OF[ext], fmt = String(req.query.format || "").toLowerCase();
  if (!kind || !KINDS[kind][fmt]) throw Error("Formato no disponible");
  const st = await fsp.stat(f); if (!st.isFile() || st.size > 40 * 1048576) throw Error("Archivo no válido o demasiado grande");
  const work = path.join(TMP, "docs-cv-" + crypto.randomBytes(6).toString("hex")); await fsp.mkdir(work, { recursive: true });
  try { const inp = path.join(work, "doc." + ext); await fsp.copyFile(f, inp); await sofficeFile(inp, fmt, kind, null, o => sendFile(res, path.basename(f, path.extname(f)), fmt, kind, o)); }
  finally { await fsp.rm(work, { recursive: true, force: true }); }
}));

function parseCsv(t) { // CSV con comillas → filas
  const rows = []; let r = [], c = "", q = false;
  for (let i = 0; i < t.length; i++) {
    const ch = t[i];
    if (q) { if (ch === '"') { if (t[i + 1] === '"') { c += '"'; i++; } else q = false; } else c += ch; }
    else if (ch === '"') q = true; else if (ch === ",") { r.push(c); c = ""; } else if (ch === "\n") { r.push(c); rows.push(r); r = []; c = ""; } else if (ch !== "\r") c += ch;
  }
  if (c || r.length) { r.push(c); rows.push(r); }
  return rows;
}

if (!process.env.SB_TEST) { sweep(); setInterval(sweep, 3600000).unref(); lo.find().catch(() => { }); } // detecta LibreOffice al arrancar para saber si se muestra la opción
module.exports = router;
module.exports._t = { vlist, snapshot, load, readContent, THEMES, LAYOUTS, render, sheetFile, slidesFile, htmlFile, formula, parseCsv, soffice }; // para pruebas
