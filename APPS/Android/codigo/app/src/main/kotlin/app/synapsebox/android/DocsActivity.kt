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
import android.widget.FrameLayout
import android.graphics.Color
import android.graphics.Typeface
import android.text.Layout
import android.text.Spannable
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.AbsoluteSizeSpan
import android.text.style.AlignmentSpan
import android.text.style.BackgroundColorSpan
import android.text.style.BulletSpan
import android.text.style.ForegroundColorSpan
import android.text.style.StrikethroughSpan
import android.text.style.StyleSpan
import android.text.style.SubscriptSpan
import android.text.style.SuperscriptSpan
import android.text.style.URLSpan
import android.text.style.UnderlineSpan
import androidx.core.text.HtmlCompat
import android.text.Html
import android.graphics.drawable.GradientDrawable
import android.widget.ScrollView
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

/** Editor móvil con aspecto de Office: texto (Word), hoja de cálculo (Excel) y presentaciones (PowerPoint). Autoguarda cada 30 s y al salir. */
class DocEditorActivity : SecureActivity() {
    private lateinit var id: String
    private var kind = "text"; private var name = ""; private var fmt = "docx"
    private var dirty = false; private var loaded = false; private var busy = false
    private lateinit var st: Api.OfficeStatus
    private lateinit var status: TextView
    private lateinit var nameEt: EditText
    private lateinit var ribbonBox: LinearLayout
    private lateinit var area: LinearLayout
    private val h = Handler(Looper.getMainLooper())
    private val tick = object : Runnable { override fun run() { save(false); h.postDelayed(this, 30000) } }
    private val onSurf get() = themeColor(com.google.android.material.R.attr.colorOnSurface, Color.GRAY)
    private val surf get() = themeColor(com.google.android.material.R.attr.colorSurface, Color.WHITE)
    private val kc get() = when (kind) { "sheet" -> 0xFF217346.toInt(); "slides" -> 0xFFC43E1C.toInt(); else -> 0xFF2B579A.toInt() }

    // texto
    private var text: EditText? = null
    private var zoom = 1f
    // hoja
    private var rows = ArrayList<ArrayList<String>>()
    private var styles = JSONObject()
    private var dr = 0; private var dc = 0
    private var ar = 0; private var ac = 0; private var er = 0; private var ec = 0
    private var fx: EditText? = null
    private var quiet = false
    private val cells = HashMap<Int, TextView>()
    private var grid: TableLayout? = null
    private val recalc = Runnable { refreshCells() }
    // presentación
    private var theme = "clasico"
    private var slides = ArrayList<Slide>()
    private var cur = 0
    private var big: SlideView? = null
    private var strip: LinearLayout? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Prefs.token == null) { startActivity(Intent(this, LoginActivity::class.java)); finish(); return }
        id = intent.getStringExtra("id") ?: run { finish(); return }
        val b = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        nameEt = input(b, "Nombre del documento", InputType.TYPE_CLASS_TEXT)
        nameEt.addTextChangedListener(watch { if (loaded) mark() })
        val bar = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        fun small(t: String, f: () -> Unit) { val x = btn(bar, t, 1, f); x.layoutParams = LinearLayout.LayoutParams(0, -2, 1f); x.textSize = 13f; x.maxLines = 1; x.setPadding(px(4), 0, px(4), 0); x.isAllCaps = false }
        small("Guardar") { save(true) }; small("Exportar") { export() }; small("Más…") { more() }
        b.addView(bar)
        ribbonBox = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; layoutParams = LinearLayout.LayoutParams(-1, -2).apply { topMargin = px(8) } }
        b.addView(ribbonBox)
        status = TextView(this).apply { text = "Cargando…"; textSize = 12f; setTextColor(Color.WHITE); setPadding(px(12), px(5), px(12), px(5)); setBackgroundColor(0xFF666666.toInt()) }
        b.addView(status)
        area = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }; b.addView(area)
        setContentView(page(hero("Documento", "Editor"), b))
        lifecycleScope.launch {
            try {
                val (s, d) = withContext(Dispatchers.IO) { Api.renewIfNeeded(); Api.officeStatus() to Api.docGet(id) }
                st = s; kind = d.optString("kind"); name = d.optString("name"); fmt = d.optString("fmt")
                nameEt.setText(name); status.setBackgroundColor(kc); build(d.getJSONObject("content"))
            } catch (e: Exception) { if (e is AuthException) { Prefs.clearSession(); startActivity(Intent(this@DocEditorActivity, LoginActivity::class.java)) } else toast(e.message ?: "Error"); finish() }
        }
    }
    private fun toast(m: String) = Toast.makeText(this, m, Toast.LENGTH_LONG).show()
    private fun watch(f: () -> Unit) = object : TextWatcher {
        override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
        override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
        override fun afterTextChanged(s: Editable?) { f() }
    }
    private fun mark() { dirty = true; if (loaded) info("Cambios sin guardar") }
    private fun info(t: String) { status.text = t }
    override fun onResume() { super.onResume(); h.postDelayed(tick, 30000) }
    override fun onPause() { super.onPause(); h.removeCallbacks(tick); save(false) }

    // ---------- cinta de opciones con pestañas ----------
    private fun ribbon(tabs: List<Pair<String, List<Pair<String, () -> Any?>>>>) {
        ribbonBox.removeAllViews()
        val tabRow = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; setBackgroundColor(kc); setPadding(px(6), px(4), px(6), 0) }
        val sv = HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false }
        val tools = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; setPadding(px(4), px(6), px(4), px(6)); gravity = Gravity.CENTER_VERTICAL }
        sv.addView(tools)
        val tabViews = ArrayList<TextView>()
        fun show(i: Int) {
            for ((k, t) in tabViews.withIndex()) { t.setTextColor(if (k == i) kc else Color.WHITE); t.background = if (k == i) GradientDrawable().apply { setColor(surf); cornerRadii = floatArrayOf(px(8).toFloat(), px(8).toFloat(), px(8).toFloat(), px(8).toFloat(), 0f, 0f, 0f, 0f) } else null }
            tools.removeAllViews(); for ((label, f) in tabs[i].second) tools.addView(tool(label, f))
        }
        for ((i, t) in tabs.withIndex()) {
            val tv = TextView(this).apply { text = t.first; textSize = 14f; setPadding(px(16), px(8), px(16), px(8)); setOnClickListener { show(i) } }
            tabViews.add(tv); tabRow.addView(tv)
        }
        ribbonBox.addView(tabRow); ribbonBox.addView(sv); show(0)
    }
    private fun tool(label: String, f: () -> Any?) = TextView(this).apply {
        text = label; textSize = 14f; gravity = Gravity.CENTER; setTextColor(onSurf); minWidth = px(44)
        setPadding(px(12), px(8), px(12), px(8)); background = GradientDrawable().apply { setStroke(1, 0x44888888); cornerRadius = px(8).toFloat() }
        layoutParams = LinearLayout.LayoutParams(-2, -2).apply { marginEnd = px(6) }; setOnClickListener { f() }
    }
    private val PALETTE = listOf("Negro" to 0xFF000000.toInt(), "Rojo" to 0xFFC00000.toInt(), "Naranja" to 0xFFED7D31.toInt(), "Amarillo" to 0xFFFFD966.toInt(), "Verde" to 0xFF217346.toInt(), "Azul" to 0xFF2B579A.toInt(), "Morado" to 0xFF7030A0.toInt(), "Gris" to 0xFF7F7F7F.toInt(), "Blanco" to 0xFFFFFFFF.toInt())
    private fun pickColor(title: String, f: (Int) -> Unit) {
        AlertDialog.Builder(this).setTitle(title).setItems(PALETTE.map { it.first }.toTypedArray()) { _, i -> f(PALETTE[i].second) }.show()
    }

    // ---------- construcción según el tipo ----------
    private fun build(c: JSONObject) {
        area.removeAllViews()
        when (kind) {
            "sheet" -> {
                styles = c.optJSONObject("styles") ?: JSONObject()
                c.optJSONArray("bold")?.let { b -> for (k in 0 until b.length()) { val key = b.getString(k); val o = styles.optJSONObject(key) ?: JSONObject(); o.put("b", 1); styles.put(key, o) } }
                val a = c.getJSONArray("rows"); rows = ArrayList((0 until a.length()).map { r -> val x = a.getJSONArray(r); ArrayList((0 until x.length()).map { x.optString(it) }) })
                sheetUi()
            }
            "slides" -> {
                theme = c.optString("theme", "clasico").ifEmpty { "clasico" }
                val a = c.getJSONArray("slides")
                slides = ArrayList((0 until a.length()).map { val o = a.getJSONObject(it); Slide(o.optString("layout", if (it == 0) "title" else "content"), o.optString("title"), o.optString("body"), o.optString("body2")) })
                if (slides.isEmpty()) slides.add(Slide("title", "", "", "")); slidesUi()
            }
            else -> {
                val html = c.optString("html")
                if (Regex("(?i)<(table|img)\\b").containsMatchIn(html)) {
                    AlertDialog.Builder(this).setTitle("Documento con tablas o imágenes")
                        .setMessage("Este documento tiene tablas o imágenes y aquí no se pueden editar: si lo guardas desde el móvil se perderán. Para conservarlas, ábrelo en el navegador.")
                        .setPositiveButton("Editar igualmente") { _, _ -> textUi(html) }
                        .setNeutralButton("Abrir en el navegador") { _, _ -> Browse.open(this, Prefs.server + "/office.html"); finish() }
                        .setNegativeButton("Cancelar") { _, _ -> finish() }.setCancelable(false).show()
                } else textUi(html)
            }
        }
    }
    private fun started() { loaded = true; info("Listo · se guarda solo cada 30 s") }

    // ===================== TEXTO (estilo Word) =====================
    private fun textUi(html: String) {
        val desk = FrameLayout(this).apply { setBackgroundColor(0xFFDDE1E8.toInt()); setPadding(px(8), px(12), px(8), px(12)) }
        val e = EditText(this).apply {
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
            setBackgroundColor(Color.WHITE); setTextColor(0xFF111111.toInt()); setHintTextColor(0x66000000); hint = "Escribe aquí…"
            setPadding(px(18), px(22), px(18), px(22)); minLines = 18; gravity = Gravity.TOP; textSize = 16f; elevation = px(3).toFloat()
        }
        val sp = SpannableStringBuilder(HtmlCompat.fromHtml(html.ifBlank { "<p></p>" }, HtmlCompat.FROM_HTML_MODE_COMPACT))
        while (sp.isNotEmpty() && sp[sp.length - 1] == '\n') sp.delete(sp.length - 1, sp.length)
        e.setText(sp, TextView.BufferType.EDITABLE); text = e
        desk.addView(e, FrameLayout.LayoutParams(-1, -2)); area.addView(desk)
        e.addTextChangedListener(watch { dirty = true; wordCount() })
        ribbon(listOf(
            "Inicio" to listOf("N" to { tglStyle(Typeface.BOLD) }, "K" to { tglStyle(Typeface.ITALIC) }, "S" to { tglSpan(UnderlineSpan::class.java) { UnderlineSpan() } }, "ab̶" to { tglSpan(StrikethroughSpan::class.java) { StrikethroughSpan() } },
                "x²" to { tglSpan(SuperscriptSpan::class.java) { SuperscriptSpan() } }, "x₂" to { tglSpan(SubscriptSpan::class.java) { SubscriptSpan() } },
                "Color" to { pickColor("Color de fuente") { c -> setSpan(ForegroundColorSpan::class.java, ForegroundColorSpan(c)) } }, "Resaltar" to { pickColor("Resaltado") { c -> setSpan(BackgroundColorSpan::class.java, BackgroundColorSpan(c)) } },
                "Tamaño" to { sizeDlg() }, "Estilo" to { styleDlg() },
                "⯇" to { align(Layout.Alignment.ALIGN_NORMAL) }, "≡" to { align(Layout.Alignment.ALIGN_CENTER) }, "⯈" to { align(Layout.Alignment.ALIGN_OPPOSITE) }, "• Lista" to { bullet() }, "1. Lista" to { numbered() }),
            "Insertar" to listOf("🔗 Enlace" to { linkDlg() }, "― Línea" to { insert("\n──────────────\n") }, "Fecha" to { insert(java.text.DateFormat.getDateInstance().format(Date())) }, "Símbolo" to { symDlg() }, "Tabla / imagen (web)" to { toast("Las tablas e imágenes se insertan desde el navegador"); Browse.open(this, Prefs.server + "/office.html") }),
            "Vista" to listOf("A−" to { zoom = (zoom - .1f).coerceAtLeast(.6f); e.textSize = 16f * zoom }, "A+" to { zoom = (zoom + .1f).coerceAtMost(2f); e.textSize = 16f * zoom }, "🔍 Buscar y reemplazar" to { findDlg() })
        ))
        wordCount(); started()
    }
    private fun wordCount() { val t = text?.text?.toString().orEmpty().trim(); info("${if (t.isEmpty()) 0 else t.split(Regex("\\s+")).size} palabras · ${t.length} caracteres" + if (dirty) " · sin guardar" else "") }
    private fun selRange(): IntArray? { val e = text ?: return null; val a = minOf(e.selectionStart, e.selectionEnd); val b = maxOf(e.selectionStart, e.selectionEnd); if (a < 0 || a == b) { toast("Selecciona primero el texto"); return null }; return intArrayOf(a, b) }
    private fun tglStyle(style: Int) {
        val r = selRange() ?: return; val ed = text!!.text
        val ex = ed.getSpans(r[0], r[1], StyleSpan::class.java).filter { it.style == style }
        if (ex.isNotEmpty()) ex.forEach { ed.removeSpan(it) } else ed.setSpan(StyleSpan(style), r[0], r[1], Spanned.SPAN_EXCLUSIVE_EXCLUSIVE); mark()
    }
    private fun <T : Any> tglSpan(cls: Class<T>, make: () -> T) {
        val r = selRange() ?: return; val ed = text!!.text; val ex = ed.getSpans(r[0], r[1], cls)
        if (ex.isNotEmpty()) ex.forEach { ed.removeSpan(it) } else ed.setSpan(make(), r[0], r[1], Spanned.SPAN_EXCLUSIVE_EXCLUSIVE); mark()
    }
    private fun <T : Any> setSpan(cls: Class<T>, span: T) {
        val r = selRange() ?: return; val ed = text!!.text; ed.getSpans(r[0], r[1], cls).forEach { ed.removeSpan(it) }
        ed.setSpan(span, r[0], r[1], Spanned.SPAN_EXCLUSIVE_EXCLUSIVE); mark()
    }
    private fun sizeDlg() { val pts = listOf(8, 10, 11, 12, 14, 18, 24, 32, 48); AlertDialog.Builder(this).setTitle("Tamaño de fuente").setItems(pts.map { "$it pt" }.toTypedArray()) { _, i -> setSize(pts[i]) }.show() }
    private fun setSize(pt: Int) { setSpan(AbsoluteSizeSpan::class.java, AbsoluteSizeSpan((pt * 1.3333f).toInt(), true)) }
    private fun para(): IntArray { val e = text!!; val t = e.text.toString(); val a = minOf(e.selectionStart, e.selectionEnd).coerceAtLeast(0); val b = maxOf(e.selectionStart, e.selectionEnd).coerceAtLeast(0); val s = t.lastIndexOf('\n', a - 1) + 1; val en = t.indexOf('\n', b).let { if (it < 0) t.length else it }; return intArrayOf(s, en) }
    private fun align(al: Layout.Alignment) { val p = para(); val ed = text!!.text; if (p[0] >= p[1]) return; ed.getSpans(p[0], p[1], AlignmentSpan::class.java).forEach { ed.removeSpan(it) }; ed.setSpan(AlignmentSpan.Standard(al), p[0], p[1], Spanned.SPAN_EXCLUSIVE_EXCLUSIVE); mark() }
    private fun bullet() { val p = para(); val ed = text!!.text; if (p[0] >= p[1]) { toast("Escribe primero una línea"); return }; val ex = ed.getSpans(p[0], p[1], BulletSpan::class.java); if (ex.isNotEmpty()) ex.forEach { ed.removeSpan(it) } else ed.setSpan(BulletSpan(24), p[0], p[1], Spanned.SPAN_EXCLUSIVE_EXCLUSIVE); mark() }
    private fun numbered() { val p = para(); val ed = text!!.text; val line = ed.subSequence(p[0], p[1]).toString(); val m = Regex("^\\d+\\.\\s").find(line); if (m != null) ed.delete(p[0], p[0] + m.value.length) else ed.insert(p[0], "1. "); mark() }
    private fun styleDlg() {
        AlertDialog.Builder(this).setTitle("Estilos").setItems(arrayOf("Normal", "Título 1", "Título 2", "Título 3")) { _, i ->
            val p = para(); val ed = text!!.text; if (p[0] >= p[1]) return@setItems
            ed.getSpans(p[0], p[1], AbsoluteSizeSpan::class.java).forEach { ed.removeSpan(it) }; ed.getSpans(p[0], p[1], StyleSpan::class.java).filter { it.style == Typeface.BOLD }.forEach { ed.removeSpan(it) }; ed.getSpans(p[0], p[1], ForegroundColorSpan::class.java).forEach { ed.removeSpan(it) }
            if (i > 0) { val pt = intArrayOf(0, 20, 16, 13)[i]; ed.setSpan(AbsoluteSizeSpan((pt * 1.3333f).toInt(), true), p[0], p[1], Spanned.SPAN_EXCLUSIVE_EXCLUSIVE); ed.setSpan(StyleSpan(Typeface.BOLD), p[0], p[1], Spanned.SPAN_EXCLUSIVE_EXCLUSIVE); ed.setSpan(ForegroundColorSpan(if (i < 3) 0xFF2F5496.toInt() else 0xFF1F3763.toInt()), p[0], p[1], Spanned.SPAN_EXCLUSIVE_EXCLUSIVE) }
            mark()
        }.show()
    }
    private fun linkDlg() {
        val r = selRange() ?: return
        val v = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(px(20), px(8), px(20), 0) }
        val u = input(v, "Dirección (https://…)", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI, "https://")
        AlertDialog.Builder(this).setTitle("Enlace").setView(v).setPositiveButton("Insertar") { _, _ -> val x = u.text.toString().trim(); if (x.startsWith("http://") || x.startsWith("https://") || x.startsWith("mailto:")) { text!!.text.setSpan(URLSpan(x), r[0], r[1], Spanned.SPAN_EXCLUSIVE_EXCLUSIVE); mark() } }.setNegativeButton("Cancelar", null).show()
    }
    private fun insert(s: String) { val e = text ?: return; e.text.insert(maxOf(e.selectionStart, 0), s); mark() }
    private fun symDlg() { val l = "© ® ™ € £ ¥ § ° ± × ÷ ≠ ≤ ≥ ∞ → ← ↑ ↓ • ✓ ★".split(" "); AlertDialog.Builder(this).setTitle("Símbolo").setItems(l.toTypedArray()) { _, i -> insert(l[i]) }.show() }
    private fun findDlg() {
        val v = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(px(20), px(8), px(20), 0) }
        val a = input(v, "Buscar"); val b = input(v, "Reemplazar por")
        AlertDialog.Builder(this).setTitle("Buscar y reemplazar").setView(v).setPositiveButton("Reemplazar todo") { _, _ ->
            val f = a.text.toString(); if (f.isEmpty()) return@setPositiveButton; val ed = text!!.text; var n = 0; var i = ed.toString().indexOf(f)
            while (i >= 0) { ed.replace(i, i + f.length, b.text.toString()); n++; i = ed.toString().indexOf(f, i + b.text.length) }
            toast("$n reemplazos"); if (n > 0) mark()
        }.setNegativeButton("Cancelar", null).show()
    }

    // ===================== HOJA DE CÁLCULO (estilo Excel) =====================
    private fun colName(n: Int) = SheetEngine.colName(n)
    private fun sty(r: Int, c: Int): JSONObject? = styles.optJSONObject("$r,$c")
    private fun rng() = intArrayOf(minOf(ar, er), minOf(ac, ec), maxOf(ar, er), maxOf(ac, ec))
    private fun sheetUi() {
        var lr = 0; var lc = 0
        for ((r, row) in rows.withIndex()) for ((c, v) in row.withIndex()) if (v.isNotEmpty()) { lr = maxOf(lr, r); lc = maxOf(lc, c) }
        dr = minOf(rows.size, maxOf(lr + 15, 20)); dc = minOf(rows[0].size, maxOf(lc + 3, 8))
        val f = input(area, "Celda A1", InputType.TYPE_CLASS_TEXT); fx = f
        f.addTextChangedListener(watch { if (!quiet) { val v = f.text.toString(); if (rows[ar][ac] != v) { rows[ar][ac] = v; mark(); h.removeCallbacks(recalc); h.postDelayed(recalc, 500) } } })
        val hs = HorizontalScrollView(this); val tb = TableLayout(this); hs.addView(tb); area.addView(hs)
        val more = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        val m1 = btn(more, "Mostrar más filas", 1) { if (dr < rows.size) dr = minOf(rows.size, dr + 10) else { rows.add(ArrayList(List(rows[0].size) { "" })); dr++; mark() }; redraw() }
        val m2 = btn(more, "Más columnas", 1) { if (dc < rows[0].size) dc = minOf(rows[0].size, dc + 4) else { rows.forEach { it.add("") }; dc++; mark() }; redraw() }
        m1.layoutParams = LinearLayout.LayoutParams(0, -2, 1f); m2.layoutParams = LinearLayout.LayoutParams(0, -2, 1f); area.addView(more)
        grid = tb
        ribbon(listOf(
            "Inicio" to listOf("N" to { tog("b") }, "K" to { tog("i") }, "S" to { tog("u") },
                "Color" to { pickColor("Color de fuente") { c -> fmt { it.put("fg", hex(c)) } } }, "Relleno" to { pickColor("Color de relleno") { c -> fmt { it.put("bg", hex(c)) } } },
                "⯇" to { fmt { it.put("a", "l") } }, "≡" to { fmt { it.put("a", "c") } }, "⯈" to { fmt { it.put("a", "r") } },
                "+ Fila" to { insRow() }, "+ Columna" to { insCol() }, "− Fila" to { delRow() }, "− Columna" to { delCol() }, "Borrar" to { clearR(false) }, "Quitar formato" to { clearR(true) }),
            "Fórmulas" to listOf("Σ Autosuma" to { autosum() }, "ƒx Función" to { fnDlg() }),
            "Datos" to listOf("Ordenar A→Z" to { sort(1) }, "Ordenar Z→A" to { sort(-1) })
        ))
        redraw(); started()
    }
    private fun hex(c: Int) = String.format("#%06x", c and 0xFFFFFF)
    private fun cellBg(on: Boolean, fill: Int?) = GradientDrawable().apply {
        setStroke(if (on) px(2) else 1, if (on) kc else 0x33888888); if (fill != null) setColor(fill) else if (on) setColor(0x22888888)
    }
    private fun inSel(r: Int, c: Int): Boolean { val s = rng(); return r in s[0]..s[2] && c in s[1]..s[3] }
    private fun paint(tv: TextView, r: Int, c: Int, cache: HashMap<Int, Any>) {
        val v = SheetEngine.value(rows, r, c, cache); val s = sty(r, c)
        tv.text = if (rows[r][c].isEmpty()) "" else SheetEngine.show(v)
        val style = (if (s?.optInt("b") == 1) Typeface.BOLD else 0) or (if (s?.optInt("i") == 1) Typeface.ITALIC else 0)
        tv.setTypeface(null, style); tv.paintFlags = if (s?.optInt("u") == 1) tv.paintFlags or android.graphics.Paint.UNDERLINE_TEXT_FLAG else tv.paintFlags and android.graphics.Paint.UNDERLINE_TEXT_FLAG.inv()
        val fg = s?.optString("fg").orEmpty(); tv.setTextColor(if (fg.startsWith("#")) Color.parseColor(fg) else onSurf)
        tv.gravity = Gravity.CENTER_VERTICAL or when (s?.optString("a")) { "c" -> Gravity.CENTER_HORIZONTAL; "r" -> Gravity.END; "l" -> Gravity.START; else -> if (v is Double) Gravity.END else Gravity.START }
        val bgs = s?.optString("bg").orEmpty()
        tv.background = cellBg(r == ar && c == ac, if (bgs.startsWith("#")) Color.parseColor(bgs) else if (inSel(r, c) && !(r == ar && c == ac)) 0x33888888 else null)
    }
    private fun refreshCells() {
        val cache = HashMap<Int, Any>()
        for ((k, tv) in cells) paint(tv, k / 1000, k % 1000, cache)
        stats()
    }
    private fun stats() {
        val s = rng(); val cache = HashMap<Int, Any>(); val n = ArrayList<Double>()
        for (r in s[0]..s[2]) for (c in s[1]..s[3]) { val v = SheetEngine.value(rows, r, c, cache); if (v is Double) n.add(v) }
        info(if (s[0] == s[2] && s[1] == s[3]) "${colName(ac)}${ar + 1} · listo" else "Promedio: ${SheetEngine.show(if (n.isEmpty()) 0.0 else n.sum() / n.size)}   Recuento: ${n.size}   Suma: ${SheetEngine.show(n.sum())}")
    }
    private fun select(r: Int, c: Int, extend: Boolean) {
        if (extend) { er = r; ec = c } else { ar = r; ac = c; er = r; ec = c }
        quiet = true; fx?.setText(rows[ar][ac]); fx?.setSelection(fx?.text?.length ?: 0); quiet = false
        ((fx?.parent as? View)?.parent as? com.google.android.material.textfield.TextInputLayout)?.hint = "Celda " + colName(ac) + (ar + 1)
        refreshCells()
    }
    private fun redraw() {
        val tb = grid ?: return; tb.removeAllViews(); cells.clear()
        if (ar >= dr) { ar = 0; er = 0 }; if (ac >= dc) { ac = 0; ec = 0 }
        val w = px(96); val hgt = px(40)
        val head = TableRow(this); head.addView(TextView(this).apply { minWidth = px(34) })
        for (c in 0 until dc) head.addView(TextView(this).apply { text = colName(c); gravity = Gravity.CENTER; setTextColor(Color.WHITE); setBackgroundColor(kc); textSize = 12f; width = w; setPadding(0, px(4), 0, px(4)) })
        tb.addView(head)
        for (ri in 0 until dr) {
            val tr = TableRow(this)
            tr.addView(TextView(this).apply { text = "${ri + 1}"; alpha = .7f; textSize = 12f; gravity = Gravity.CENTER; minWidth = px(34); setBackgroundColor(0x22888888) })
            for (ci in 0 until dc) tr.addView(TextView(this).apply {
                textSize = 13f; maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END
                width = w; height = hgt; setPadding(px(6), 0, px(6), 0)
                setOnClickListener { select(ri, ci, false) }
                setOnLongClickListener { select(ri, ci, true); true }
                cells[ri * 1000 + ci] = this
            })
            tb.addView(tr)
        }
        select(ar, ac, false)
    }
    private fun fmt(f: (JSONObject) -> Unit) {
        val s = rng()
        for (r in s[0]..s[2]) for (c in s[1]..s[3]) { val k = "$r,$c"; val o = styles.optJSONObject(k) ?: JSONObject(); f(o); if (o.length() == 0) styles.remove(k) else styles.put(k, o) }
        mark(); refreshCells()
    }
    private fun tog(p: String) { val on = sty(rng()[0], rng()[1])?.optInt(p) != 1; fmt { if (on) it.put(p, 1) else it.remove(p) } }
    private fun clearR(onlyStyle: Boolean) {
        val s = rng(); for (r in s[0]..s[2]) for (c in s[1]..s[3]) { if (!onlyStyle) rows[r][c] = ""; styles.remove("$r,$c") }
        mark(); select(ar, ac, false)
    }
    private fun remap(d: (Int, Int) -> Pair<Int, Int>?) { val o = JSONObject(); for (k in styles.keys()) { val (r, c) = k.split(",").map { it.toInt() }; d(r, c)?.let { o.put("${it.first},${it.second}", styles.get(k)) } }; styles = o }
    private fun insRow() { rows.add(ar, ArrayList(List(rows[0].size) { "" })); remap { r, c -> (if (r >= ar) r + 1 else r) to c }; dr = minOf(rows.size, dr + 1); mark(); redraw() }
    private fun insCol() { rows.forEach { it.add(ac, "") }; remap { r, c -> r to (if (c >= ac) c + 1 else c) }; dc = minOf(rows[0].size, dc + 1); mark(); redraw() }
    private fun delRow() { if (rows.size > 1) { rows.removeAt(ar); remap { r, c -> if (r == ar) null else (if (r > ar) r - 1 else r) to c }; dr = minOf(dr, rows.size); mark(); redraw() } }
    private fun delCol() { if (rows[0].size > 1) { rows.forEach { it.removeAt(ac) }; remap { r, c -> if (c == ac) null else r to (if (c > ac) c - 1 else c) }; dc = minOf(dc, rows[0].size); mark(); redraw() } }
    private fun autosum() {
        val cache = HashMap<Int, Any>(); val s = rng()
        if (s[0] == s[2] && s[1] == s[3]) {
            var r = ar - 1; while (r >= 0 && SheetEngine.value(rows, r, ac, cache) is Double) r--
            if (r == ar - 1) { toast("No hay números encima para sumar"); return }
            rows[ar][ac] = "=SUM(${colName(ac)}${r + 2}:${colName(ac)}$ar)"
        } else { val rr = if (s[2] + 1 < rows.size) s[2] + 1 else s[2]; rows[rr][s[1]] = "=SUM(${colName(s[1])}${s[0] + 1}:${colName(s[3])}${s[2] + 1})"; ar = rr; ac = s[1]; er = rr; ec = ac; if (rr >= dr) dr = rr + 1 }
        mark(); redraw()
    }
    private fun fnDlg() {
        val l = listOf("SUM", "AVERAGE", "MIN", "MAX", "COUNT", "COUNTA", "PRODUCT", "ROUND", "ABS", "SQRT", "INT", "MOD", "POWER", "IF", "AND", "OR", "NOT", "CONCAT", "LEN", "UPPER", "LOWER", "PI")
        AlertDialog.Builder(this).setTitle("Insertar función").setItems(l.toTypedArray()) { _, i -> fx?.setText("=" + l[i] + "("); fx?.setSelection(fx?.text?.length ?: 0); fx?.requestFocus() }.show()
    }
    private fun sort(dir: Int) {
        val cache = HashMap<Int, Any>(); val k = ac
        val ix = rows.indices.filter { rows[it][k].isNotEmpty() }
        val data = ix.map { i -> rows[i] to (0 until rows[i].size).map { j -> styles.optJSONObject("$i,$j") } }
        val order = ix.indices.sortedWith { a, b ->
            val x = SheetEngine.value(rows, ix[a], k, cache); val y = SheetEngine.value(rows, ix[b], k, cache)
            dir * (if (x is Double && y is Double) x.compareTo(y) else SheetEngine.show(x).compareTo(SheetEngine.show(y)))
        }
        ix.forEachIndexed { n, dst -> val d = data[order[n]]; rows[dst] = d.first; d.second.forEachIndexed { j, s -> if (s != null) styles.put("$dst,$j", s) else styles.remove("$dst,$j") } }
        mark(); redraw()
    }

    // ===================== PRESENTACIÓN (estilo PowerPoint) =====================
    private fun th() = st.themes.firstOrNull { it.id == theme } ?: st.themes.first()
    private fun slidesUi() {
        area.removeAllViews()
        val hs = HorizontalScrollView(this); val sl = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; setPadding(0, px(8), 0, px(8)) }; hs.addView(sl); strip = sl; area.addView(hs)
        val v = SlideView(this, th(), st.layouts, slides[cur]) { field -> editField(field) }; big = v
        area.addView(v, LinearLayout.LayoutParams(-1, -2))
        label(area, "Toca el título o el texto de la diapositiva para escribir. Una línea por viñeta. Los diseños están en la pestaña «Diseño».", 12f, alpha = .6f, top = 8)
        ribbon(listOf(
            "Inicio" to listOf("＋ Nueva" to { layoutDlg("Nueva diapositiva") { k -> slides.add(cur + 1, Slide(k, "", "", "")); cur++; mark(); slidesUi() } }, "⧉ Duplicar" to { val s = slides[cur]; slides.add(cur + 1, Slide(s.layout, s.title, s.body, s.body2)); cur++; mark(); slidesUi() },
                "🗑 Eliminar" to { if (slides.size > 1) { slides.removeAt(cur); cur = maxOf(0, cur - 1); mark(); slidesUi() } }, "↑" to { if (cur > 0) { val t = slides.removeAt(cur); slides.add(cur - 1, t); cur--; mark(); slidesUi() } }, "↓" to { if (cur < slides.size - 1) { val t = slides.removeAt(cur); slides.add(cur + 1, t); cur++; mark(); slidesUi() } },
                "Disposición" to { layoutDlg("Disposición") { k -> slides[cur].layout = k; mark(); slidesUi() } }, "▶ Presentar" to { present(0) }, "▶ Desde esta" to { present(cur) }),
            "Diseño" to st.themes.map { t -> ("● " + t.name) to { theme = t.id; mark(); slidesUi() } }
        ))
        for ((i, s) in slides.withIndex()) {
            val c = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(px(4), 0, px(4), 0); setOnClickListener { cur = i; slidesUi() } }
            c.addView(TextView(this).apply { text = "${i + 1}"; textSize = 11f; gravity = Gravity.CENTER; alpha = .7f })
            c.addView(SlideView(this, th(), st.layouts, s).apply { isClickable = false; setBackgroundColor(if (i == cur) kc else 0) ; setPadding(px(2), px(2), px(2), px(2)) }, LinearLayout.LayoutParams(px(130), -2))
            sl.addView(c)
        }
        started(); info("Diapositiva ${cur + 1} de ${slides.size} · diseño ${th().name}")
    }
    private fun layoutDlg(title: String, f: (String) -> Unit) { AlertDialog.Builder(this).setTitle(title).setItems(st.layouts.map { it.name }.toTypedArray()) { _, i -> f(st.layouts[i].key) }.show() }
    private fun editField(field: String) {
        val s = slides[cur]; val v = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(px(20), px(8), px(20), 0) }
        val cur0 = when (field) { "title" -> s.title; "body2" -> s.body2; else -> s.body }
        val e = input(v, if (field == "title") "Título" else "Texto (una línea por viñeta)", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES, cur0)
        if (field != "title") { e.setSingleLine(false); e.minLines = 5; e.gravity = Gravity.TOP }
        AlertDialog.Builder(this).setTitle(if (field == "title") "Título" else "Texto").setView(v).setPositiveButton("Listo") { _, _ ->
            val t = e.text.toString(); when (field) { "title" -> s.title = t; "body2" -> s.body2 = t; else -> s.body = t }; mark(); slidesUi()
        }.setNegativeButton("Cancelar", null).show()
    }
    private fun present(from: Int) {
        var k = from
        val d = android.app.Dialog(this, android.R.style.Theme_Black_NoTitleBar_Fullscreen)
        val box = FrameLayout(this).apply { setBackgroundColor(Color.BLACK) }
        fun draw() { box.removeAllViews(); box.addView(SlideView(this, th(), st.layouts, slides[k]), FrameLayout.LayoutParams(-1, -2, Gravity.CENTER)) }
        box.setOnClickListener { if (k < slides.size - 1) { k++; draw() } else d.dismiss() }
        d.setContentView(box); draw(); d.show()
    }

    // ---------- guardado ----------
    private fun content(): JSONObject = when (kind) {
        "sheet" -> JSONObject().put("rows", JSONArray(rows.map { JSONArray(it) })).put("styles", styles)
        "slides" -> JSONObject().put("theme", theme).put("slides", JSONArray(slides.map { JSONObject().put("layout", it.layout).put("title", it.title).put("body", it.body).put("body2", it.body2) }))
        else -> JSONObject().put("html", text?.text?.let { if (it.isEmpty()) "<p><br></p>" else Html.toHtml(it, Html.TO_HTML_PARAGRAPH_LINES_CONSECUTIVE) } ?: "<p><br></p>")
    }
    private fun save(force: Boolean, after: (() -> Unit)? = null) {
        if (!loaded || busy || (!dirty && !force)) { after?.invoke(); return }
        busy = true; info("Guardando…")
        val c = content(); val n = nameEt.text.toString().trim().ifEmpty { name }
        lifecycleScope.launch {
            try {
                val saved = withContext(Dispatchers.IO) { Api.docSave(id, c, n, fmt) }
                name = saved; dirty = false; info("Guardado · Documentos/$saved.$fmt"); after?.invoke()
            } catch (e: Exception) { info("Error al guardar"); toast(e.message ?: "Error") } finally { busy = false }
        }
    }

    // ---------- exportar y más ----------
    private fun export() {
        val f = st.formats[kind].orEmpty(); if (f.isEmpty()) return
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
                0 -> { val f = st.formats[kind].orEmpty(); AlertDialog.Builder(this).setTitle("Formato del archivo").setItems(f.map { "." + it }.toTypedArray()) { _, k -> fmt = f[k]; mark(); save(true) }.show() }
                1 -> save(true) { Browse.open(this, Prefs.server + "/office.html") }
                else -> AlertDialog.Builder(this).setTitle("Eliminar documento").setMessage("Se borrará el documento y su archivo en Documentos.").setPositiveButton("Eliminar") { _, _ ->
                    lifecycleScope.launch { try { withContext(Dispatchers.IO) { Api.docDelete(id) }; dirty = false; finish() } catch (e: Exception) { toast(e.message ?: "Error") } }
                }.setNegativeButton("Cancelar", null).show()
            }
        }.show()
    }
}
