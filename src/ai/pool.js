// Grupo de IAs con rotación automática: elige qué IA atiende cada petición y, si falla, pasa a la siguiente.
// Estado de salud en memoria (se pierde al reiniciar): pausa temporal de cada IA según el error (límite por minuto, cuota agotada, clave mala…).
const { getConfig, usable, label } = require("./config");

const st = new Map(); // id -> { until, kind, last_error, uses, fails, ok_at }
const S = id => { let s = st.get(id); if (!s) st.set(id, s = { until: 0, kind: "", last_error: "", uses: 0, fails: 0, ok_at: 0 }); return s; };
const sleep = ms => new Promise(r => setTimeout(r, ms));
let rr = 0;

// Clasifica un error del proveedor → { kind, ms (pausa) }
//   rate = límite por minuto · quota = cuota diaria/crédito agotado · auth = clave rechazada · model = modelo inexistente
//   transient = caída temporal/red · bad = la petición no le gusta a esta IA (se prueba otra, sin pausa)
function classify(err) {
  const s = err.status || 0, t = String(err.detail || "").toLowerCase();
  if (err.net) return { kind: "transient", ms: 15000 };
  if (s === 429 || /resource_exhausted|rate.?limit|too many requests|quota/.test(t) && s !== 402) {
    if (/per.?day|daily|billing|exceeded your current quota|insufficient|credit|tokens per day|monthly/.test(t) && !/per.?minute|retry/.test(t)) return { kind: "quota", ms: 3600e3 };
    return { kind: "rate", ms: Math.min(Math.max(err.retryAfter || 30000, 3000), 600e3) };
  }
  if (s === 402 || /insufficient.*(credit|fund|balance)|payment required/.test(t)) return { kind: "quota", ms: 3600e3 };
  if (s === 401 || s === 403) return { kind: "auth", ms: 600e3 };
  if (s === 404 || /model.*(not found|does not exist|not supported)/.test(t)) return { kind: "model", ms: 600e3 };
  if (s === 408 || s === 409 || s === 425 || s >= 500) return { kind: "transient", ms: 15000 };
  return { kind: "bad", ms: 0 };
}
const WHY = { rate: "límite por minuto", quota: "cuota agotada", auth: "clave rechazada", model: "modelo no disponible", transient: "fallo temporal", bad: "petición rechazada" };

function mark(e, err) {
  const s = S(e.id), k = classify(err); s.fails++; s.kind = k.kind; s.last_error = (err.message || "") + (err.detail ? " · " + String(err.detail).replace(/\s+/g, " ").slice(0, 160) : "");
  s.until = k.ms ? Date.now() + k.ms : 0; return k;
}
const okMark = e => { const s = S(e.id); s.uses++; s.kind = ""; s.until = 0; s.ok_at = Date.now(); s.used_at = Date.now(); };
const wait = id => Math.max(0, S(id).until - Date.now());

// Estado público de una IA (para el panel)
function status(id) {
  const s = st.get(id); if (!s) return { state: "idle", cooldown: 0, last_error: "", uses: 0, fails: 0 };
  const w = Math.ceil(wait(id) / 1000);
  return { state: w ? "cooldown" : s.kind ? "error" : s.uses ? "ok" : "idle", cooldown: w, reason: w ? WHY[s.kind] || "" : "", last_error: s.last_error, uses: s.uses, fails: s.fails };
}
function forget(pool) { const ids = new Set(pool.map(e => e.id)); for (const k of [...st.keys()]) if (!ids.has(k)) st.delete(k); }
function reset(id) { st.delete(id); }

// Ejecuta fn(entrada) con la IA que toque; si falla antes de emitir nada, prueba la siguiente.
// opts.started() → true si ya se envió texto al usuario (no se puede cambiar de IA a mitad de respuesta).
async function run(fn, opts = {}) {
  const cfg = getConfig(), list = cfg.pool.filter(usable);
  if (!cfg.on || !list.length) throw Object.assign(Error("La IA no está activada"), {});
  let order = list;
  if (cfg.rotation === "roundrobin" && list.length > 1) { const o = rr++ % list.length; order = list.slice(o).concat(list.slice(0, o)); }
  const log = []; let last;
  const free = () => order.filter(e => !wait(e.id));
  // Si todas están en pausa, espera a la que se libere antes si falta poco
  if (!free().length) {
    const soon = order.slice().sort((a, b) => wait(a.id) - wait(b.id))[0];
    if (wait(soon.id) <= 20000) await sleep(wait(soon.id) + 100);
  }
  for (const e of order) {
    if (wait(e.id)) { log.push(`${label(e)}: en pausa (${WHY[S(e.id).kind] || "error"}, ${Math.ceil(wait(e.id) / 1000)} s)`); continue; }
    for (let attempt = 0; attempt < 2; attempt++) {
      try { const r = await fn(e); okMark(e); return r; }
      catch (err) {
        if (err.aborted || !err.provider || opts.started?.()) throw err;
        last = err; const k = mark(e, err);
        const alone = !order.some(x => x !== e && !wait(x.id) && !log.some(l => l.startsWith(label(x))));
        if (attempt === 0 && alone && ((k.kind === "rate" && k.ms <= 10000) || k.kind === "transient")) { S(e.id).until = 0; await sleep(k.kind === "rate" ? k.ms + 200 : 1500); continue; }
        log.push(`${label(e)}: ${err.message}${err.detail ? " · " + String(err.detail).replace(/\s+/g, " ").slice(0, 140) : ""}`); break;
      }
    }
  }
  if (log.length === 1 && last) throw last; // una sola IA: su error tal cual
  const e = Object.assign(Error(last ? "Todas las IAs configuradas fallaron o están en pausa; prueba de nuevo en un momento" : "Todas las IAs configuradas están en pausa por límites; prueba de nuevo en un momento"), { provider: true, detail: log.join(" | ") });
  throw e;
}

module.exports = { run, status, forget, reset, classify, _st: st };
