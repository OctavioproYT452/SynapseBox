package app.synapsebox.android

import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.webkit.MimeTypeMap
import android.widget.EditText
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.TableLayout
import android.widget.TableRow
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AlertDialog
import androidx.core.content.FileProvider
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.Date

private val KIND = mapOf("text" to "Documento de texto", "sheet" to "Hoja de cálculo", "slides" to "Presentación")

/** Documentos del servidor (2.30+, necesita LibreOffice en el servidor): lista, creación y apertura de archivos existentes. */
class DocsActivity : ToolActivity("Documentos", "Texto, hojas y presentaciones en tu servidor", "2.30") {
    private var ok = true
    override fun header(b: LinearLayout) {
        btn(b, "Documento de texto", 0) { create("text") }
        btn(b, "Hoja de cálculo", 1) { create("sheet") }
        btn(b, "Presentación", 1) { create("slides") }
        btn(b, "Abrir un archivo existente", 1) {
            val v = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(px(20), px(8), px(20), 0) }
            val p = field(v, "Ruta en tu carpeta (docx, odt, rtf, txt, html, xlsx, ods, csv)")
            AlertDialog.Builder(this).setTitle("Abrir archivo").setView(v).setPositiveButton("Abrir") { _, _ ->
                val path = p.text.toString().trim(); if (path.isEmpty()) return@setPositiveButton
                toast("Convirtiendo…")
                lifecycleScope.launch { try { val id = withContext(Dispatchers.IO) { Api.docImport(path) }; edit(id) } catch (e: Exception) { fail(e) } }
            }.setNegativeButton("Cancelar", null).show()
        }
    }
    private fun create(kind: String) {
        if (!ok) { toast("LibreOffice no está disponible en el servidor"); return }
        val v = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(px(20), px(8), px(20), 0) }
        val n = field(v, "Nombre", KIND[kind] ?: "Documento")
        AlertDialog.Builder(this).setTitle("Nuevo — " + KIND[kind]).setView(v).setPositiveButton("Crear") { _, _ ->
            lifecycleScope.launch { try { val id = withContext(Dispatchers.IO) { Api.docCreate(kind, n.text.toString().trim().ifEmpty { "Sin título" }) }; edit(id) } catch (e: Exception) { fail(e) } }
        }.setNegativeButton("Cancelar", null).show()
    }
    private fun edit(id: String) = startActivity(Intent(this, DocEditorActivity::class.java).putExtra("id", id))
    private var first = true
    override fun onResume() { super.onResume(); if (first) first = false else refresh() }
    override fun fetch(): () -> Unit {
        val st = Api.officeStatus(); ok = st.available
        if (!st.available) return { label(box, "Este servidor no tiene LibreOffice instalado, así que los documentos no están disponibles. Pídele al administrador que lo instale.", 14f, alpha = .8f, top = 16) }
        val l = Api.docs()
        return {
            label(box, "Se guardan solos cada 30 segundos en tu carpeta Documentos y se pueden exportar a docx, pdf, xlsx, pptx y más.", 12f, alpha = .6f, top = 12)
            if (l.isEmpty()) empty("Aún no tienes documentos.") else for (d in l)
                row(R.drawable.ic_file, d.name, (KIND[d.kind] ?: d.kind) + " · ." + d.fmt + " · " + dt.format(Date(d.updated))) { edit(d.id) }
        }
    }
}

/** Editor móvil: texto sin formato, celdas de hoja de cálculo y diapositivas. Autoguarda cada 30 s y al salir. */
class DocEditorActivity : SecureActivity() {
    private lateinit var id: String
    private var kind = "text"; private var name = ""; private var fmt = "docx"
    private var dirty = false; private var loaded = false; private var busy = false
    private var formats: Map<String, List<String>> = emptyMap()
    private lateinit var status: TextView
    private lateinit var nameEt: EditText
    private lateinit var area: LinearLayout
    private var text: EditText? = null
    private var rows = ArrayList<ArrayList<String>>()
    private var bold: JSONArray = JSONArray()
    private var slides = ArrayList<Array<String>>()
    private val h = Handler(Looper.getMainLooper())
    private val tick = object : Runnable { override fun run() { save(false); h.postDelayed(this, 30000) } }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Prefs.token == null) { startActivity(Intent(this, LoginActivity::class.java)); finish(); return }
        id = intent.getStringExtra("id") ?: run { finish(); return }
        val b = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        nameEt = input(b, "Nombre del documento", InputType.TYPE_CLASS_TEXT)
        nameEt.addTextChangedListener(watch { if (loaded) mark() })
        val bar = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        fun small(t: String, f: () -> Unit) { val x = btn(bar, t, 1, f); x.layoutParams = LinearLayout.LayoutParams(0, -2, 1f) }
        small("Guardar") { save(true) }; small("Exportar") { export() }; small("Más…") { more() }
        b.addView(bar)
        status = label(b, "Cargando…", 12f, alpha = .6f, top = 6)
        area = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }; b.addView(area)
        setContentView(page(hero("Documento", "Editor"), b))
        lifecycleScope.launch {
            try {
                val (st, d) = withContext(Dispatchers.IO) { Api.renewIfNeeded(); Api.officeStatus() to Api.docGet(id) }
                formats = st.formats; kind = d.optString("kind"); name = d.optString("name"); fmt = d.optString("fmt")
                nameEt.setText(name); build(d.getJSONObject("content"))
            } catch (e: Exception) { if (e is AuthException) { Prefs.clearSession(); startActivity(Intent(this@DocEditorActivity, LoginActivity::class.java)) } else toast(e.message ?: "Error"); finish() }
        }
    }
    private fun toast(m: String) = Toast.makeText(this, m, Toast.LENGTH_LONG).show()
    private fun watch(f: () -> Unit) = object : TextWatcher {
        override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
        override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
        override fun afterTextChanged(s: Editable?) { f() }
    }
    private fun mark() { dirty = true; status.text = "Cambios sin guardar" }
    override fun onResume() { super.onResume(); h.postDelayed(tick, 30000) }
    override fun onPause() { super.onPause(); h.removeCallbacks(tick); save(false) }

    // ---------- construcción según el tipo ----------
    private fun build(c: JSONObject) {
        area.removeAllViews()
        when (kind) {
            "sheet" -> {
                bold = c.optJSONArray("bold") ?: JSONArray()
                val a = c.getJSONArray("rows"); rows = ArrayList((0 until a.length()).map { r -> val x = a.getJSONArray(r); ArrayList((0 until x.length()).map { x.optString(it) }) })
                sheetUi()
            }
            "slides" -> {
                val a = c.getJSONArray("slides"); slides = ArrayList((0 until a.length()).map { val o = a.getJSONObject(it); arrayOf(o.optString("title"), o.optString("body")) })
                if (slides.isEmpty()) slides.add(arrayOf("", "")); slidesUi()
            }
            else -> {
                val html = c.optString("html")
                if (Regex("(?i)<(table|img|ul|ol|li|h[1-6]|b|i|u|font|span|a|blockquote|pre|strong|em)\\b").containsMatchIn(html)) {
                    AlertDialog.Builder(this).setTitle("Documento con formato")
                        .setMessage("Este documento tiene formato (títulos, listas, tablas o imágenes). Si lo editas aquí se guardará como texto sin formato. Para conservarlo, ábrelo en el navegador.")
                        .setPositiveButton("Editar como texto") { _, _ -> textUi(html) }
                        .setNeutralButton("Abrir en el navegador") { _, _ -> Browse.open(this, Prefs.server + "/office.html"); finish() }
                        .setNegativeButton("Cancelar") { _, _ -> finish() }.setCancelable(false).show()
                } else textUi(html)
            }
        }
    }
    private fun htmlToText(h: String): String {
        var t = h.replace(Regex("(?i)<p>\\s*<br\\s*/?>\\s*</p>"), "<p></p>").replace(Regex("(?i)<br\\s*/?>"), "\n").replace(Regex("(?i)</(p|div|h[1-6]|li|tr|blockquote|pre)>"), "\n").replace(Regex("<[^>]+>"), "")
        t = t.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
        return t.trimEnd('\n')
    }
    private fun textToHtml(t: String) = t.split("\n").joinToString("") { l -> if (l.isEmpty()) "<p><br></p>" else "<p>" + l.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;") + "</p>" }
    private fun textUi(html: String) {
        val e = input(area, "Escribe aquí…", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES, htmlToText(html))
        e.setSingleLine(false); e.minLines = 16; e.gravity = Gravity.TOP; text = e
        e.addTextChangedListener(watch { mark() }); started()
    }
    private fun sheetUi() {
        label(area, "Las fórmulas empiezan por = (por ejemplo =SUM(A1:A5)) y se calculan al abrir o exportar el documento.", 12f, alpha = .6f, top = 4)
        val bars = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val ar = btn(bars, "+ Fila", 1) { rows.add(ArrayList(List(rows[0].size) { "" })); mark(); redraw() }
        val ac = btn(bars, "+ Columna", 1) { rows.forEach { it.add("") }; mark(); redraw() }
        ar.layoutParams = LinearLayout.LayoutParams(0, -2, 1f); ac.layoutParams = LinearLayout.LayoutParams(0, -2, 1f)
        area.addView(bars)
        val hs = HorizontalScrollView(this); val tb = TableLayout(this); hs.addView(tb); area.addView(hs)
        grid = tb; redraw(); started()
    }
    private var grid: TableLayout? = null
    private fun redraw() {
        val tb = grid ?: return; tb.removeAllViews()
        val head = TableRow(this); head.addView(TextView(this))
        for (c in 0 until rows[0].size) head.addView(TextView(this).apply { text = colName(c); gravity = Gravity.CENTER; alpha = .6f; textSize = 12f; minWidth = px(110) })
        tb.addView(head)
        for ((ri, r) in rows.withIndex()) {
            val tr = TableRow(this)
            tr.addView(TextView(this).apply { text = "${ri + 1}"; alpha = .6f; textSize = 12f; setPadding(px(6), 0, px(6), 0) })
            for (ci in 0 until r.size) tr.addView(EditText(this).apply {
                setText(r[ci]); textSize = 13f; setSingleLine(); minWidth = px(110); setPadding(px(6), px(6), px(6), px(6))
                addTextChangedListener(watch { val v = text.toString(); if (rows[ri][ci] != v) { rows[ri][ci] = v; mark() } })
            })
            tb.addView(tr)
        }
    }
    private fun colName(n: Int): String { var k = n + 1; var s = ""; while (k > 0) { s = ('A' + (k - 1) % 26) + s; k = (k - 1) / 26 }; return s }
    private fun slidesUi() {
        area.removeAllViews()
        btn(area, "+ Diapositiva", 1) { slides.add(arrayOf("", "")); mark(); editSlide(slides.size - 1) }
        for ((i, s) in slides.withIndex()) {
            val r = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(px(8), px(12), px(8), px(12)); isClickable = true; setOnClickListener { editSlide(i) } }
            r.addView(TextView(this).apply { text = "${i + 1}. " + s[0].ifEmpty { "(sin título)" }; textSize = 15f })
            r.addView(TextView(this).apply { text = s[1].replace('\n', ' ').take(100); textSize = 12f; alpha = .65f })
            area.addView(r)
        }
        started()
    }
    private fun editSlide(i: Int) {
        val v = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(px(20), px(8), px(20), 0) }
        val t = input(v, "Título", InputType.TYPE_CLASS_TEXT, slides[i][0])
        val b = input(v, "Texto (una línea por viñeta)", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE, slides[i][1])
        b.setSingleLine(false); b.minLines = 5; b.gravity = Gravity.TOP
        val d = AlertDialog.Builder(this).setTitle("Diapositiva ${i + 1}").setView(v)
            .setPositiveButton("Listo") { _, _ -> slides[i] = arrayOf(t.text.toString(), b.text.toString()); mark(); slidesUi() }
            .setNegativeButton("Cancelar") { _, _ -> slidesUi() }
        if (slides.size > 1) d.setNeutralButton("Eliminar") { _, _ -> slides.removeAt(i); mark(); slidesUi() }
        d.show()
    }
    private fun started() { loaded = true; status.text = "Listo · se guarda solo cada 30 s" }

    // ---------- guardado ----------
    private fun content(): JSONObject = when (kind) {
        "sheet" -> JSONObject().put("rows", JSONArray(rows.map { JSONArray(it) })).put("bold", bold)
        "slides" -> JSONObject().put("slides", JSONArray(slides.map { JSONObject().put("title", it[0]).put("body", it[1]) }))
        else -> JSONObject().put("html", textToHtml(text?.text?.toString().orEmpty()))
    }
    private fun save(force: Boolean, after: (() -> Unit)? = null) {
        if (!loaded || busy || (!dirty && !force)) { after?.invoke(); return }
        busy = true; status.text = "Guardando…"
        val c = content(); val n = nameEt.text.toString().trim().ifEmpty { name }
        lifecycleScope.launch {
            try {
                val saved = withContext(Dispatchers.IO) { Api.docSave(id, c, n, fmt) }
                name = saved; dirty = false; status.text = "Guardado · Documentos/$saved.$fmt"; after?.invoke()
            } catch (e: Exception) { status.text = "Error al guardar"; toast(e.message ?: "Error") } finally { busy = false }
        }
    }

    // ---------- exportar y más ----------
    private fun export() {
        val f = formats[kind].orEmpty(); if (f.isEmpty()) return
        AlertDialog.Builder(this).setTitle("Exportar y compartir").setItems(f.map { it.uppercase() }.toTypedArray()) { _, i ->
            val fm = f[i]
            save(true) {
                toast("Convirtiendo…")
                lifecycleScope.launch {
                    try {
                        val file = withContext(Dispatchers.IO) { val d = File(cacheDir, "docs").apply { mkdirs() }; val o = File(d, name.replace(Regex("[^\\p{L}\\p{N} ._-]"), "_") + "." + fm); Api.docExport(id, fm, o); o }
                        val uri = FileProvider.getUriForFile(this@DocEditorActivity, packageName + ".files", file)
                        val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(fm) ?: "application/octet-stream"
                        startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType(mime).putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), "Enviar ${fm.uppercase()}"))
                    } catch (e: Exception) { toast(e.message ?: "Error") }
                }
            }
        }.setNeutralButton("Guardar copia en el servidor") { _, _ ->
            AlertDialog.Builder(this).setTitle("Guardar en Documentos").setItems(f.map { it.uppercase() }.toTypedArray()) { _, i ->
                save(true) { lifecycleScope.launch { try { val p = withContext(Dispatchers.IO) { Api.docSaveAs(id, f[i]) }; toast("Guardado en $p") } catch (e: Exception) { toast(e.message ?: "Error") } } }
            }.show()
        }.show()
    }
    private fun more() {
        AlertDialog.Builder(this).setItems(arrayOf("Formato del archivo guardado (.$fmt)", "Abrir el editor completo en el navegador", "Eliminar documento")) { _, i ->
            when (i) {
                0 -> { val f = formats[kind].orEmpty(); AlertDialog.Builder(this).setTitle("Formato del archivo").setItems(f.map { "." + it }.toTypedArray()) { _, k -> fmt = f[k]; mark(); save(true) }.show() }
                1 -> save(true) { Browse.open(this, Prefs.server + "/office.html") }
                else -> AlertDialog.Builder(this).setTitle("Eliminar documento").setMessage("Se borrará el documento y su archivo en Documentos.").setPositiveButton("Eliminar") { _, _ ->
                    lifecycleScope.launch { try { withContext(Dispatchers.IO) { Api.docDelete(id) }; dirty = false; finish() } catch (e: Exception) { toast(e.message ?: "Error") } }
                }.setNegativeButton("Cancelar", null).show()
            }
        }.show()
    }
}
