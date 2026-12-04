// Historial de inicios de sesión de cada usuario (2.29.0): fecha, IP, dispositivo y si fue correcto. Se guardan 180 días y 200 por usuario.
const { run, all, now } = require("../db");
const clean = (s, n) => String(s ?? "").replace(/[\u0000-\u001f]/g, " ").slice(0, n);
const NATIVE = /^(android|windows|linux|macos|ios|app)$/i;
let last = 0;
function record(req, uid, ok) {
  try {
    const b = req.body || {}, dev = NATIVE.test(String(b.client || "")) ? `[${String(b.client).toLowerCase()}] ${clean(b.device, 40)} ` : "";
    run("INSERT INTO login_log(user_id,ts,ip,ua,ok) VALUES(?,?,?,?,?)", uid, now(), clean(req.ip, 64), clean(dev + (req.headers["user-agent"] || ""), 160), ok ? 1 : 0);
    if (now() - last > 36e5) { last = now(); run("DELETE FROM login_log WHERE ts<?", now() - 180 * 864e5); }
    run("DELETE FROM login_log WHERE user_id=? AND id NOT IN (SELECT id FROM login_log WHERE user_id=? ORDER BY id DESC LIMIT 200)", uid, uid);
  } catch { /* el historial nunca debe impedir iniciar sesión */ }
}
const recent = (uid, n = 50) => all("SELECT ts,ip,ua,ok FROM login_log WHERE user_id=? ORDER BY id DESC LIMIT ?", uid, n).map(r => ({ ...r, ok: !!r.ok }));
module.exports = { record, recent };
