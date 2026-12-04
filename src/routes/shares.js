// Gestión de enlaces para compartir (crear, listar y revocar).
const router = require("express").Router();
const crypto = require("crypto"), fsp = require("fs").promises, path = require("path");
const { all, get, run, now, hash } = require("../db");
const { wrap } = require("../lib/utils");
const { base, fileOf } = require("../lib/paths");
const { need } = require("../middleware/auth");

const maxDl = v => { v = Math.floor(Number(v)); return v > 0 ? Math.min(v, 1e6) : null; };
router.post("/api/share", need, wrap(async (req, res) => {
  const f = fileOf(req), s = await fsp.stat(f), days = Number(req.body.days) || 0, token = crypto.randomBytes(12).toString("base64url");
  run("INSERT INTO shares(token,user_id,path,is_dir,expires_at,created_at,pw,max_dl,dl_count) VALUES(?,?,?,?,?,?,?,?,0)", token, req.user.id, path.relative(base(req.user), f), s.isDirectory() ? 1 : 0, days > 0 ? now() + days * 864e5 : null, now(), req.body.password ? hash(String(req.body.password)) : null, maxDl(req.body.max_downloads));
  res.json({ success: true, url: `${req.protocol}://${req.get("host")}/s/${token}` });
}));
// Lista de mis enlaces (sin exponer el hash de la contraseña): incluye url, si tiene contraseña, límite y descargas hechas
router.get("/api/shares", need, (req, res) => {
  const host = `${req.protocol}://${req.get("host")}`;
  res.json({ shares: all("SELECT token,path,is_dir,expires_at,created_at,pw IS NOT NULL locked,max_dl,IFNULL(dl_count,0) dl_count FROM shares WHERE user_id=? ORDER BY created_at DESC", req.user.id).map(s => ({ ...s, locked: !!s.locked, url: `${host}/s/${s.token}`, expired: !!(s.expires_at && s.expires_at < now()) })) });
});
// Cambiar un enlace existente: {token, days (0 = sin caducidad), max_downloads (0 = sin límite), password ("" la quita), reset_count}
router.post("/api/share/update", need, wrap(async (req, res) => {
  const b = req.body || {}, s = get("SELECT * FROM shares WHERE token=? AND user_id=?", String(b.token), req.user.id);
  if (!s) throw Error("Enlace no encontrado");
  if (b.days !== undefined) { const d = Number(b.days) || 0; run("UPDATE shares SET expires_at=? WHERE token=?", d > 0 ? now() + d * 864e5 : null, s.token); }
  if (b.max_downloads !== undefined) run("UPDATE shares SET max_dl=? WHERE token=?", maxDl(b.max_downloads), s.token);
  if (b.password !== undefined) run("UPDATE shares SET pw=? WHERE token=?", String(b.password) ? hash(String(b.password)) : null, s.token);
  if (b.reset_count) run("UPDATE shares SET dl_count=0 WHERE token=?", s.token);
  res.json({ success: true });
}));
router.post("/api/share/revoke", need, (req, res) => { run("DELETE FROM shares WHERE token=? AND user_id=?", String(req.body.token), req.user.id); res.json({ success: true }); });

module.exports = router;
