// Cliente LLM (API compatible con OpenAI). Desde 2.35.0 todas las llamadas pasan por el grupo de IAs (pool.js): reintentos y rotación automática.
// llm() y llmStream() conservan su firma: el primer argumento (la config) se ignora, la IA la elige el grupo.
const crypto = require("crypto");
const { PROVIDERS, DEF, LLM_TIMEOUT } = require("./constants");
const { getConfig, usable, label } = require("./config");
const { cleanUrl, cleanModel, cleanKey } = require("./validate");
const pool = require("./pool");

const baseOf = e => PROVIDERS[e.provider]?.base || (e.provider === "ollama" ? (e.base || DEF.ollamaUrl).replace(/\/+$/, "") + "/v1" : (e.base || "").replace(/\/+$/, ""));
const isGemini = e => e.provider === "gemini" || /generativelanguage\.googleapis\.com/.test(e.base || "");
const THINK = /gemini-(?:[3-9]|\d{2})/i;
const id9 = id => crypto.createHash("sha1").update(String(id)).digest("base64").replace(/[^A-Za-z0-9]/g, "").padEnd(9, "0").slice(0, 9);

// Adapta el historial a las manías de cada proveedor (Gemini 3 exige devolver la «thought_signature»; Mistral pide ids de 9 caracteres; varios rechazan contenido vacío)
function prep(e, messages) {
  const gem = isGemini(e), mis = e.provider === "mistral", names = new Map(), mid = id => mis ? id9(id) : id, think = gem && THINK.test(e.model);
  return messages.map(m => {
    if (m.role === "assistant" && m.tool_calls?.length) {
      return { role: "assistant", content: m.content || null, tool_calls: m.tool_calls.map((k, i) => {
        names.set(k.id, k.function?.name);
        const o = { id: mid(k.id), type: "function", function: { name: k.function.name, arguments: k.function.arguments } };
        if (gem) { const sig = k.extra_content?.google?.thought_signature; if (sig) o.extra_content = { google: { thought_signature: sig } }; else if (think && i === 0) o.extra_content = { google: { thought_signature: "skip_thought_signature_validator" } }; }
        return o;
      }) };
    }
    if (m.role === "tool") { const o = { role: "tool", tool_call_id: mid(m.tool_call_id), content: String(m.content ?? "").trim() ? String(m.content) : "(vacío)" }; const n = m.name || names.get(m.tool_call_id); if (n && (gem || mis)) o.name = n; return o; }
    if (m.role === "assistant" && !String(m.content || "").trim()) return { role: "assistant", content: "(sin texto)" };
    return m;
  });
}
function request(e, messages, tools, stream) {
  const headers = { "Content-Type": "application/json" };
  if (e.key) headers.Authorization = "Bearer " + e.key;
  if (e.provider === "openrouter") { headers["X-Title"] = "SynapseBox"; headers["HTTP-Referer"] = "https://github.com/OctavioproYT452/SynapseBox"; }
  const body = { model: e.model, messages: prep(e, messages), stream };
  if (PROVIDERS[e.provider]?.temperature !== false) body.temperature = 0.2; // los modelos GPT-5 de OpenAI no admiten otra temperatura que la de por defecto
  if (tools) { body.tools = tools; body.tool_choice = "auto"; }
  return { url: baseOf(e) + "/chat/completions", headers, body: JSON.stringify(body) };
}
const fail = (msg, detail, extra) => Object.assign(Error(msg), { detail, provider: true }, extra);
const netErr = (e, timedOut) => fail(timedOut ? "El proveedor de IA tardó demasiado en responder" : "No se pudo conectar con el proveedor de IA", e.message + (e.cause?.message ? " - " + e.cause.message : ""), { net: true });
// Error HTTP del proveedor: conserva el código y el tiempo de espera que sugiere (Retry-After o retryDelay de Gemini)
function httpErr(r, txt) {
  let ra = 0; const h = Number(r.headers.get("retry-after")); if (h > 0) ra = h * 1000;
  const m = /"retryDelay"\s*:\s*"([\d.]+)s"/.exec(txt) || /retry in ([\d.]+)\s*s/i.exec(txt); if (m) ra = Math.max(ra, Number(m[1]) * 1000);
  return fail(`El proveedor de IA devolvió un error (${r.status})`, txt.slice(0, 300), { status: r.status, retryAfter: ra });
}

async function llmOne(e, messages, tools, timeout) {
  const q = request(e, messages, tools, false); let r, txt;
  try { r = await fetch(q.url, { method: "POST", headers: q.headers, body: q.body, signal: AbortSignal.timeout(timeout) }); txt = await r.text(); }
  catch (x) { throw netErr(x, x.name === "TimeoutError"); }
  if (!r.ok) throw httpErr(r, txt);
  let j; try { j = JSON.parse(txt); } catch { throw fail("Respuesta inesperada del proveedor de IA", txt.slice(0, 300)); }
  if (j.error) throw fail("El proveedor de IA devolvió un error", JSON.stringify(j.error).slice(0, 300), { status: Number(j.error.code) || 0 });
  const m = j.choices?.[0]?.message; if (!m) throw fail("Respuesta inesperada del proveedor de IA", txt.slice(0, 300));
  return m;
}
const llm = (c, messages, tools, timeout = LLM_TIMEOUT) => pool.run(e => llmOne(e, messages, tools, timeout));

const complete = s => { try { JSON.parse(s); return s.trim() !== ""; } catch { return false; } };
// Streaming (SSE): onText(delta) recibe el texto según llega y onTool(index, {id,name,chars,first}) avisa de cada llamada a herramienta en construcción.
async function streamOne(e, messages, tools, { onText, onTool, signal, idle = 60000, total = 240000, mark }) {
  const q = request(e, messages, tools, true);
  const ac = new AbortController(); let timer, why = "";
  const arm = ms => { clearTimeout(timer); timer = setTimeout(() => { why = "timeout"; ac.abort(); }, ms); };
  const onAbort = () => { why = why || "abort"; ac.abort(); }; signal?.addEventListener("abort", onAbort); if (signal?.aborted) onAbort();
  const t0 = Date.now(); arm(idle);
  try {
    let r;
    try { r = await fetch(q.url, { method: "POST", headers: q.headers, body: q.body, signal: ac.signal }); }
    catch (x) { if (why === "abort") throw Object.assign(Error("Cancelado"), { aborted: true }); throw netErr(x, why === "timeout"); }
    if (!r.ok) throw httpErr(r, (await r.text().catch(() => "")).slice(0, 600));
    let content = "", calls = [];
    const feed = d => {
      if (!d) return;
      if (typeof d.content === "string" && d.content) { content += d.content; mark(); onText?.(d.content); }
      for (const tc of d.tool_calls || []) {
        let i = Number.isInteger(tc.index) ? tc.index : (tc.id || tc.function?.name ? calls.length : Math.max(0, calls.length - 1));
        const cur = calls[i];
        // Gemini manda varias llamadas en paralelo todas con index 0: si llega otra con nombre/id distinto, es una llamada nueva
        if (cur && cur.function.name && ((tc.id && cur.id && tc.id !== cur.id) || (tc.function?.name && !tc.id && complete(cur.function.arguments)))) i = calls.length;
        const k = calls[i] ??= { id: "", type: "function", function: { name: "", arguments: "" } }, isNew = !k.function.name && !k._seen;
        if (tc.id) k.id = tc.id; if (tc.function?.name) k.function.name += tc.function.name;
        if (tc.extra_content) k.extra_content = tc.extra_content;
        if (typeof tc.function?.arguments === "string") k.function.arguments += tc.function.arguments;
        if (k.function.name) { k._seen = true; mark(); onTool?.(i, { id: k.id, name: k.function.name, chars: k.function.arguments.length, first: isNew }); }
      }
    };
    if (!/event-stream/i.test(r.headers.get("content-type") || "")) { // el proveedor no hizo streaming: respuesta completa
      const txt = await r.text(); let m; try { m = JSON.parse(txt).choices[0].message; } catch { throw fail("Respuesta inesperada del proveedor de IA", txt.slice(0, 300)); }
      if (m.content) { content = String(m.content); mark(); onText?.(content); }
      calls = (m.tool_calls || []).map((k, i) => { mark(); onTool?.(i, { id: k.id, name: k.function?.name, chars: String(k.function?.arguments || "").length, first: true }); return k; });
    } else {
      const dec = new TextDecoder(); let buf = "";
      try {
        for await (const chunk of r.body) {
          arm(idle); if (Date.now() - t0 > total) { why = "timeout"; ac.abort(); }
          buf += dec.decode(chunk, { stream: true });
          let nl; while ((nl = buf.indexOf("\n")) >= 0) {
            const line = buf.slice(0, nl).trim(); buf = buf.slice(nl + 1);
            if (!line.startsWith("data:")) continue; const data = line.slice(5).trim(); if (!data || data === "[DONE]") continue;
            let j; try { j = JSON.parse(data); } catch { continue; }
            const je = Array.isArray(j) ? j[0]?.error : j.error;
            if (je) throw fail("El proveedor de IA devolvió un error", JSON.stringify(je).slice(0, 300), { status: Number(je.code) || 0 });
            feed(j.choices?.[0]?.delta);
          }
        }
      } catch (x) { if (x.provider) throw x; if (why === "abort") throw Object.assign(Error("Cancelado"), { aborted: true }); throw netErr(Object.assign(x, { message: "Se cortó la conexión: " + x.message }), why === "timeout"); }
    }
    calls = calls.filter(k => k && k.function?.name).map((k, i) => ({ id: k.id || "call_" + i, type: "function", function: { name: k.function.name, arguments: k.function.arguments || "{}" }, ...(k.extra_content ? { extra_content: k.extra_content } : {}) }));
    return { role: "assistant", content, tool_calls: calls.length ? calls : undefined };
  } finally { clearTimeout(timer); signal?.removeEventListener("abort", onAbort); }
}
// Si ya se emitió texto o una herramienta al usuario no se puede cambiar de IA a mitad: el error se devuelve tal cual
function llmStream(c, messages, tools, o = {}) {
  let started = false; const mark = () => { started = true; };
  return pool.run(e => { started = false; return streamOne(e, messages, tools, { ...o, mark }); }, { started: () => started });
}
// Prueba de conexión directa con UNA IA (sin rotación): la indicada en el panel (clave en blanco = la guardada) o la guardada con ese id
async function test(b = {}) {
  const cfg = getConfig(), o = cfg.pool.find(x => x.id === b.id), prov = b.provider || o?.provider;
  if (!prov) throw Error("La IA no está configurada");
  const same = o && o.provider === prov, e = { id: "test", provider: prov, enabled: true, key: "", base: "", model: "" };
  if (prov !== "ollama") e.key = b.api_key ? cleanKey(b.api_key) : (same ? o.key : "");
  if (prov === "ollama" || prov === "custom") e.base = cleanUrl(b.base || b.url || (same && o.base) || (prov === "ollama" ? DEF.ollamaUrl : ""));
  e.model = cleanModel(b.model || (same && o.model) || PROVIDERS[prov]?.model || DEF.ollamaModel);
  if (!usable(e) && !(prov === "custom" && e.base && e.model)) throw Error("Falta la API key de esta IA");
  const m = await llmOne(e, [{ role: "user", content: "Responde solo con la palabra: ok" }], null, 30000).catch(x => { throw x.provider ? Object.assign(Error(x.message + (x.detail ? " — " + x.detail : "")), { provider: false }) : x; });
  return String(m.content || "").slice(0, 80);
}

module.exports = { llm, llmStream, test, _prep: prep, _stream: streamOne, _one: llmOne };
