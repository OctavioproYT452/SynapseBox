// Notas rápidas en el servidor (2.29.0): crear, listar, editar y borrar. Pensadas para apps (Android) y para la web.
const router = require("express").Router();
const { all, get, run, now } = require("../db");
const { wrap } = require("../lib/utils");
const { need } = require("../middleware/auth");
const logins = require("../services/logins");

const MAX_NOTES = 500, MAX_BODY = 50000;
const cut = (v, n) => String(v ?? "").replace(/\u0000/g, "").slice(0, n);
const view = n => ({ id: n.id, title: n.title, body: n.body, pinned: !!n.pinned, created_at: n.created_at, updated_at: n.updated_at });
router.get("/api/notes", need, (req, res) => {
  const q = cut(req.query.q, 100).toLowerCase(), rows = all("SELECT * FROM notes WHERE user_id=? ORDER BY pinned DESC, updated_at DESC", req.user.id);
  res.json({ notes: rows.filter(n => !q || n.title.toLowerCase().includes(q) || n.body.toLowerCase().includes(q)).map(view) });
});
router.post("/api/notes", need, wrap(async (req, res) => {
  if (get("SELECT COUNT(*) n FROM notes WHERE user_id=?", req.user.id).n >= MAX_NOTES) throw Error(`Máximo ${MAX_NOTES} notas`);
  const b = req.body || {}, t = cut(b.title, 200).trim(), body = cut(b.body, MAX_BODY);
  if (!t && !body.trim()) throw Error("La nota está vacía");
  const r = run("INSERT INTO notes(user_id,title,body,pinned,created_at,updated_at) VALUES(?,?,?,?,?,?)", req.user.id, t, body, b.pinned ? 1 : 0, now(), now());
  res.json({ success: true, id: Number(r.lastInsertRowid) });
}));
router.post("/api/notes/:id", need, wrap(async (req, res) => {
  const n = get("SELECT * FROM notes WHERE id=? AND user_id=?", Number(req.params.id), req.user.id); if (!n) throw Error("Nota no encontrada");
  const b = req.body || {};
  run("UPDATE notes SET title=?,body=?,pinned=?,updated_at=? WHERE id=?", b.title !== undefined ? cut(b.title, 200).trim() : n.title, b.body !== undefined ? cut(b.body, MAX_BODY) : n.body, b.pinned !== undefined ? (b.pinned ? 1 : 0) : n.pinned, now(), n.id);
  res.json({ success: true });
}));
router.delete("/api/notes/:id", need, (req, res) => { run("DELETE FROM notes WHERE id=? AND user_id=?", Number(req.params.id), req.user.id); res.json({ success: true }); });

// Historial de mis inicios de sesión (correctos y fallidos) para detectar accesos raros
router.get("/api/security/logins", need, (req, res) => res.json({ items: logins.recent(req.user.id, Math.min(100, Number(req.query.limit) || 50)) }));
module.exports = router;
