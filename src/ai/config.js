// Configuración de la IA: vive en la tabla "settings" y se lee al iniciar el servidor (reload()).
// Desde 2.35.0 hay un GRUPO de IAs (ai_pool): cada entrada es un proveedor + API key + modelo. Se pueden tener varias del mismo proveedor (otra clave u otro modelo
// con su propia cuota gratuita). El servidor usa la primera disponible y pasa solo a la siguiente si una se agota o falla (modo «failover»),
// o reparte las peticiones entre todas (modo «roundrobin»). Ver pool.js. Las API keys nunca salen del servidor.
const crypto = require("crypto");
const { get, run } = require("../db");
const { PROVIDERS, CLOUD, ALL, CUSTOM, DEF, MAX_POOL } = require("./constants");
const { cleanUrl, cleanModel, cleanKey, cleanCount } = require("./validate");

const getS = k => get("SELECT value FROM settings WHERE key=?", k)?.value;
const setS = (k, v) => run("INSERT OR REPLACE INTO settings VALUES(?,?)", k, String(v));
const nameOf = p => PROVIDERS[p]?.name || (p === "ollama" ? "Ollama" : CUSTOM.name);
const newId = () => crypto.randomBytes(4).toString("hex");

// Una entrada es usable si está activada y tiene lo necesario para conectar
const usable = e => !!e && e.enabled !== false && !!e.model && (e.provider === "ollama" ? !!e.base : e.provider === "custom" ? !!e.base : !!e.key);

function cleanEntry(x) {
  if (!x || !ALL.includes(x.provider)) return null;
  const id = /^[a-z0-9-]{1,24}$/.test(String(x.id || "")) ? String(x.id) : newId();
  return { id, provider: x.provider, name: String(x.name || "").slice(0, 40), key: String(x.key || ""), model: String(x.model || ""), base: String(x.base || ""), enabled: x.enabled !== false };
}
// Primera lectura tras actualizar desde ≤2.34: se construye el grupo con las claves que ya había (la IA elegida, primero)
function legacyPool() {
  const first = getS("ai_provider"), out = [];
  for (const id of CLOUD) { const P = PROVIDERS[id]; if (!P.keySetting) continue; const key = getS(P.keySetting) || ""; if (key) out.push({ id: "l-" + id, provider: id, key, model: getS(P.modelSetting) || P.model, enabled: true }); }
  if (first === "ollama") out.push({ id: "l-ollama", provider: "ollama", base: getS("ai_ollama_url") || DEF.ollamaUrl, model: getS("ai_ollama_model") || DEF.ollamaModel, enabled: true });
  out.sort((a, b) => (b.provider === first) - (a.provider === first));
  return out;
}
let cfg = { on: false, pool: [], rotation: "failover" };
function readConfig() {
  const raw = getS("ai_pool"), count = Number(getS("ai_limit_count")); let list;
  if (raw) { try { list = JSON.parse(raw); } catch { list = []; } } else list = legacyPool();
  const pool = (Array.isArray(list) ? list : []).map(cleanEntry).filter(Boolean).slice(0, MAX_POOL);
  return {
    on: (getS("ai_provider") || "none") !== "none", pool, rotation: getS("ai_rotation") === "roundrobin" ? "roundrobin" : "failover",
    count: Number.isFinite(count) && getS("ai_limit_count") !== undefined ? count : DEF.count,
    period: getS("ai_limit_period") === "day" ? "day" : "hour",
  };
}
const enabled = () => cfg.on && cfg.pool.some(usable);
function reload() { cfg = readConfig(); try { require("./pool").forget(cfg.pool); } catch { } return enabled(); }
const label = e => (e.name || nameOf(e.provider)) + " (" + e.model + ")";
const describe = () => { if (!enabled()) return "desactivada"; const u = cfg.pool.filter(usable); return label(u[0]) + (u.length > 1 ? ` + ${u.length - 1} más (${cfg.rotation === "roundrobin" ? "reparto" : "rotación automática"})` : ""); };

function writePool(list) { setS("ai_pool", JSON.stringify(list)); }
// Guarda la configuración (panel de administración y script de instalación).
//   Nuevo: { enabled, rotation, pool: [{ id?, provider, model, api_key?, base?, name?, enabled }], limit_count, limit_period }
//   Antiguo (setup-ai.js): { provider, api_key, model, url } → pone esa IA la primera del grupo.
function save(b) {
  if (b.pool !== undefined) {
    if (!Array.isArray(b.pool)) throw Error("Lista de IAs inválida");
    if (b.pool.length > MAX_POOL) throw Error("Máximo " + MAX_POOL + " IAs");
    const old = new Map(cfg.pool.map(e => [e.id, e]));
    const out = b.pool.map(x => {
      if (!x || !ALL.includes(x.provider)) throw Error("Proveedor inválido");
      const o = old.get(String(x.id)), P = PROVIDERS[x.provider], same = o && o.provider === x.provider;
      const e = { id: o ? o.id : newId(), provider: x.provider, name: String(x.name || "").trim().slice(0, 40), enabled: x.enabled !== false, key: "", base: "", model: "" };
      if (x.provider === "ollama" || x.provider === "custom") e.base = cleanUrl(x.base || (same && o.base) || (x.provider === "ollama" ? DEF.ollamaUrl : ""));
      if (x.provider !== "ollama") { const k = x.api_key ? cleanKey(x.api_key) : (same ? o.key : ""); if (!k && x.provider !== "custom") throw Error("Falta la API key de " + nameOf(x.provider)); e.key = k; }
      e.model = cleanModel(x.model || (same && o.model) || P?.model || (x.provider === "ollama" ? DEF.ollamaModel : ""));
      return e;
    });
    writePool(out);
  } else if (b.provider !== undefined) {
    const p = String(b.provider);
    if (p === "none") setS("ai_provider", "none");
    else {
      if (!ALL.includes(p)) throw Error("Proveedor inválido");
      const list = cfg.pool.slice(), i = list.findIndex(e => e.provider === p), o = i >= 0 ? list[i] : null, P = PROVIDERS[p];
      const e = { id: o?.id || newId(), provider: p, name: o?.name || "", enabled: true, key: "", base: "", model: "" };
      if (p !== "ollama") { e.key = b.api_key ? cleanKey(b.api_key) : (o?.key || ""); if (!e.key && p !== "custom") throw Error("Falta la API key de " + nameOf(p)); }
      if (p === "ollama" || p === "custom") e.base = cleanUrl(b.url || o?.base || (p === "ollama" ? DEF.ollamaUrl : ""));
      e.model = cleanModel(b.model || o?.model || P?.model || DEF.ollamaModel);
      if (i >= 0) list.splice(i, 1);
      writePool([e, ...list]); setS("ai_provider", "pool");
    }
  }
  if (b.enabled !== undefined) setS("ai_provider", b.enabled ? "pool" : "none");
  if (b.rotation !== undefined) setS("ai_rotation", b.rotation === "roundrobin" ? "roundrobin" : "failover");
  if (b.limit_count !== undefined) setS("ai_limit_count", cleanCount(b.limit_count));
  if (b.limit_period !== undefined) setS("ai_limit_period", b.limit_period === "day" ? "day" : "hour");
  if (b.pool !== undefined && b.enabled === undefined && getS("ai_provider") === undefined) setS("ai_provider", "pool");
  reload();
}
// Vista para el panel de administración (las API keys nunca salen del servidor: solo se indica si hay una guardada y sus últimos 4 caracteres)
function publicConfig() {
  const st = require("./pool").status;
  return {
    enabled: enabled(), on: cfg.on, rotation: cfg.rotation, configured: getS("ai_provider") !== undefined,
    providers: Object.fromEntries([...CLOUD.map(id => [id, { name: PROVIDERS[id].name, keys_url: PROVIDERS[id].keysUrl, default_model: PROVIDERS[id].model, free: PROVIDERS[id].free }]),
      ["ollama", { name: "Ollama (modelos locales)", keys_url: "", default_model: DEF.ollamaModel, free: "Modelos en tu propio equipo o servidor, sin límites ni clave", base: DEF.ollamaUrl }], ["custom", { name: CUSTOM.name, keys_url: "", default_model: "", free: CUSTOM.free }]]),
    pool: cfg.pool.map(e => ({ id: e.id, provider: e.provider, name: e.name, model: e.model, base: e.base, enabled: e.enabled, has_key: !!e.key, key_hint: e.key ? "…" + e.key.slice(-4) : "", usable: usable(e), ...st(e.id) })),
    limit_count: cfg.count, limit_period: cfg.period,
  };
}
const getConfig = () => cfg;

module.exports = { getConfig, reload, enabled, usable, describe, save, publicConfig, label, nameOf };
