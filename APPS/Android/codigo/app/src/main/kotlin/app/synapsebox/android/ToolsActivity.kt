package app.synapsebox.android

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.os.Bundle
import android.text.InputType
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AlertDialog
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.text.DateFormat
import java.util.Date

/** Base de las pantallas de herramientas (1.10.0): cabecera, lista, carga con aviso de error y filas con icono. */
abstract class ToolActivity(private val heading: String, private val sub: String, private val needs: String? = null) : SecureActivity() {
    protected lateinit var box: LinearLayout
    protected val dt: DateFormat by lazy { DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT) }

    protected open fun header(b: LinearLayout) {}
    protected abstract fun fetch(): () -> Unit

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Prefs.token == null) { startActivity(Intent(this, LoginActivity::class.java)); finish(); return }
        val b = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        val h = hero(heading, sub)
        header(b)
        box = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }; b.addView(box)
        setContentView(page(h, b))
        refresh()
    }

    /** Descarga los datos en segundo plano y pinta el resultado (fetch devuelve la función que dibuja, que corre en el hilo principal). */
    protected fun refresh() {
        box.removeAllViews(); label(box, "Cargando…", 14f, alpha = .7f, top = 16)
        lifecycleScope.launch {
            try { val draw = withContext(Dispatchers.IO) { Api.renewIfNeeded(); fetch() }; box.removeAllViews(); draw() }
            catch (e: Exception) { box.removeAllViews(); fail(e) }
        }
    }
    protected fun act(msg: String? = null, work: () -> Unit) {
        lifecycleScope.launch { try { withContext(Dispatchers.IO) { work() }; if (msg != null) toast(msg); refresh() } catch (e: Exception) { fail(e) } }
    }
    protected fun toast(m: String) = Toast.makeText(this, m, Toast.LENGTH_SHORT).show()
    protected fun fail(e: Exception) {
        if (e is AuthException) { Prefs.clearSession(); startActivity(Intent(this, LoginActivity::class.java)); finish(); return }
        val m = if (e is ApiException && (e.code == 404 || e.code == 405) && needs != null) "Tu servidor es antiguo: esta función necesita SynapseBox $needs o superior" else e.message ?: e.javaClass.simpleName
        Toast.makeText(this, m, Toast.LENGTH_LONG).show()
    }
    protected fun copy(label: String, text: String) { (getSystemService(CLIPBOARD_SERVICE) as ClipboardManager).setPrimaryClip(ClipData.newPlainText(label, text)); toast("Copiado") }
    protected fun shareText(text: String) { startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), "Compartir")) }
    protected fun empty(t: String) { label(box, t, 14f, alpha = .7f, top = 16) }

    protected fun row(icon: Int, title: String, sub: String, tint: Int? = null, onLong: (() -> Unit)? = null, into: LinearLayout? = null, onTap: () -> Unit = {}) {
        val r = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL; setPadding(px(8), px(12), px(8), px(12))
            val tv = TypedValue(); theme.resolveAttribute(android.R.attr.selectableItemBackground, tv, true); setBackgroundResource(tv.resourceId)
            isClickable = true; setOnClickListener { onTap() }
            if (onLong != null) setOnLongClickListener { onLong(); true }
        }
        r.addView(ImageView(this).apply { setImageResource(icon); setColorFilter(tint ?: Look.text(context)); layoutParams = LinearLayout.LayoutParams(px(26), px(26)).apply { marginEnd = px(14) } })
        val col = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; layoutParams = LinearLayout.LayoutParams(0, -2, 1f) }
        col.addView(TextView(this).apply { text = title; textSize = 15f; maxLines = 2; ellipsize = android.text.TextUtils.TruncateAt.MIDDLE })
        col.addView(TextView(this).apply { text = sub; textSize = 12f; alpha = .65f; maxLines = 3; ellipsize = android.text.TextUtils.TruncateAt.END })
        r.addView(col); (into ?: box).addView(r)
    }
    protected fun field(parent: LinearLayout, hint: String, value: String = "", type: Int = InputType.TYPE_CLASS_TEXT) = input(parent, hint, type, value)
    protected fun num(s: CharSequence?) = s?.toString()?.trim()?.toIntOrNull() ?: 0
}

/** Papelera del servidor: restaurar o eliminar para siempre. */
class TrashActivity : ToolActivity("Papelera", "Archivos borrados en el servidor") {
    override fun header(b: LinearLayout) { btn(b, "Vaciar papelera", 1) {
        AlertDialog.Builder(this).setTitle("Vaciar papelera").setMessage("Se borrará todo para siempre.").setPositiveButton("Vaciar") { _, _ -> act("Papelera vaciada") { Api.trashEmpty() } }.setNegativeButton("Cancelar", null).show() } }
    override fun fetch(): () -> Unit {
        val t = Api.trash()
        return {
            if (!t.enabled) label(box, "La papelera está desactivada en este servidor: los archivos se borran directamente.", 13f, alpha = .7f, top = 12)
            if (t.items.isEmpty()) empty("La papelera está vacía.") else {
                label(box, "${t.items.size} elemento(s) · ${fmtBytes(t.bytes)}" + if (t.days > 0) " · se eliminan a los ${t.days} días" else "", 12f, alpha = .6f, top = 12)
                for (it in t.items) row(if (it.isDir) R.drawable.ic_folder else R.drawable.ic_file, it.name, (if (it.isDir) "Carpeta" else fmtBytes(it.size)) + " · " + dt.format(Date(it.deletedAt)) + " · " + it.path.substringBeforeLast('/', "/")) {
                    AlertDialog.Builder(this).setTitle(it.name).setItems(arrayOf("Restaurar", "Eliminar para siempre")) { _, i ->
                        if (i == 0) act("Restaurado") { Api.trashRestore(it.id) } else act("Eliminado") { Api.trashDelete(it.id) }
                    }.show()
                }
            }
        }
    }
}

/** Enlaces compartidos: copiar, compartir, cambiar caducidad y límite de descargas, revocar o crear uno nuevo. */
class SharesActivity : ToolActivity("Enlaces", "Lo que compartes con otras personas", "2.29") {
    override fun header(b: LinearLayout) { btn(b, "Crear enlace", 0) { create() } }
    private fun create() {
        val v = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(px(20), px(8), px(20), 0) }
        val p = field(v, "Ruta (archivo o carpeta, p. ej. Documentos/informe.pdf)")
        val d = field(v, "Caduca en (días, 0 = nunca)", "7", InputType.TYPE_CLASS_NUMBER)
        val m = field(v, "Máximo de descargas (0 = sin límite)", "0", InputType.TYPE_CLASS_NUMBER)
        val pw = field(v, "Contraseña (opcional)", "", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD)
        AlertDialog.Builder(this).setTitle("Nuevo enlace").setView(v).setPositiveButton("Crear") { _, _ ->
            lifecycleScope.launch {
                try { val u = withContext(Dispatchers.IO) { Api.shareCreate(p.text.toString().trim().trim('/'), num(d.text), pw.text.toString(), num(m.text)) }; copy("enlace", u); refresh() } catch (e: Exception) { fail(e) }
            }
        }.setNegativeButton("Cancelar", null).show()
    }
    private fun edit(s: Api.ShareLink) {
        val v = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(px(20), px(8), px(20), 0) }
        val d = field(v, "Caduca en (días desde hoy, 0 = nunca)", "0", InputType.TYPE_CLASS_NUMBER)
        val m = field(v, "Máximo de descargas (0 = sin límite)", s.maxDl.toString(), InputType.TYPE_CLASS_NUMBER)
        AlertDialog.Builder(this).setTitle("Editar enlace").setView(v)
            .setPositiveButton("Guardar") { _, _ -> act("Guardado") { Api.shareUpdate(s.token, num(d.text), num(m.text), false) } }
            .setNeutralButton("Reiniciar contador") { _, _ -> act("Contador a cero") { Api.shareUpdate(s.token, if (s.expiresAt > 0) ((s.expiresAt - System.currentTimeMillis()) / 864_00000L).toInt().coerceAtLeast(1) else 0, s.maxDl, true) } }
            .setNegativeButton("Cancelar", null).show()
    }
    override fun fetch(): () -> Unit {
        val l = Api.shares()
        return {
            if (l.isEmpty()) empty("No tienes enlaces compartidos.") else {
                label(box, "${l.size} enlace(s)", 12f, alpha = .6f, top = 12)
                for (s in l) {
                    val parts = mutableListOf<String>()
                    parts += if (s.expired) "Caducado" else if (s.expiresAt > 0) "Caduca " + dt.format(Date(s.expiresAt)) else "Sin caducidad"
                    parts += if (s.maxDl > 0) "${s.dlCount}/${s.maxDl} descargas" else "${s.dlCount} descargas"
                    if (s.locked) parts += "con contraseña"
                    row(if (s.isDir) R.drawable.ic_folder else R.drawable.ic_file, s.path.substringAfterLast('/').ifEmpty { s.path }, parts.joinToString(" · ")) {
                        AlertDialog.Builder(this).setTitle(s.path).setItems(arrayOf("Copiar enlace", "Compartir enlace", "Editar caducidad y límite", "Revocar")) { _, i ->
                            when (i) {
                                0 -> copy("enlace", s.url); 1 -> shareText(s.url); 2 -> edit(s)
                                else -> act("Enlace revocado") { Api.shareRevoke(s.token) }
                            }
                        }.show()
                    }
                }
            }
        }
    }
}

/** Almacenamiento: reparto por tipo, carpetas más pesadas y archivos antiguos. */
class StatsActivity : ToolActivity("Almacenamiento", "En qué se va tu espacio") {
    private fun bar(parent: LinearLayout, frac: Float) {
        val t = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; layoutParams = LinearLayout.LayoutParams(-1, px(8)).apply { topMargin = px(4); bottomMargin = px(8) }; setBackgroundColor(0x22888888) }
        t.addView(View(this).apply { setBackgroundColor(Look.primary(context)); layoutParams = LinearLayout.LayoutParams(0, -1, frac.coerceIn(0.01f, 1f)) })
        t.addView(View(this).apply { layoutParams = LinearLayout.LayoutParams(0, -1, (1f - frac).coerceIn(0f, 0.99f)) })
        parent.addView(t)
    }
    override fun fetch(): () -> Unit {
        val s = Api.stats()
        return {
            val total = s.types.sumOf { it.bytes }.coerceAtLeast(1)
            val c = card(box, "Por tipo de archivo")
            label(c, "${fmtBytes(total)} en ${s.types.sumOf { it.count }} archivos" + if (s.partial) " (análisis parcial: tienes muchísimos archivos)" else "", 13f, alpha = .7f)
            for (t in s.types) { label(c, "${t.type} · ${fmtBytes(t.bytes)} · ${t.count}", 14f, top = 10); bar(c, t.bytes.toFloat() / total) }
            if (s.dirs.isNotEmpty()) {
                val d = card(box, "Carpetas que más pesan")
                val mx = s.dirs.maxOf { it.bytes }.coerceAtLeast(1)
                for (x in s.dirs.take(8)) { label(d, "${x.path} · ${fmtBytes(x.bytes)}", 14f, top = 10); bar(d, x.bytes.toFloat() / mx) }
            }
            val o = card(box, "Archivos antiguos")
            label(o, if (s.oldCount > 0) "${s.oldCount} archivo(s) sin tocar desde hace más de un año ocupan ${fmtBytes(s.oldBytes)}." else "No hay archivos sin tocar desde hace más de un año.", 14f)
            btn(o, "Abrir limpieza en el navegador", 1) { Browse.open(this, Prefs.server + "/panel.html") }
            // función local: caché de la app en este teléfono (vistas previas y descargas temporales)
            val l = card(box, "En este teléfono")
            val size = cacheDir.walkTopDown().filter { it.isFile }.sumOf { it.length() }
            val tv = label(l, "Caché de la app: ${fmtBytes(size)}", 14f)
            btn(l, "Limpiar caché", 1) { cacheDir.listFiles()?.forEach { it.deleteRecursively() }; tv.text = "Caché de la app: ${fmtBytes(0)}"; toast("Caché limpia") }
        }
    }
}

/** Notas rápidas guardadas en el servidor (disponibles también en la web). */
class NotesActivity : ToolActivity("Notas", "Apuntes rápidos en tu servidor", "2.29") {
    private var q = ""
    override fun header(b: LinearLayout) {
        btn(b, "Nueva nota", 0) { edit(null) }
        val s = input(b, "Buscar en las notas", InputType.TYPE_CLASS_TEXT)
        s.imeOptions = android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH
        s.setOnEditorActionListener { _, _, _ -> q = s.text.toString().trim(); refresh(); true }
    }
    private fun edit(n: Api.Note?) {
        val v = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(px(20), px(8), px(20), 0) }
        val t = field(v, "Título", n?.title ?: "")
        val b = field(v, "Escribe aquí…", n?.body ?: "", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE)
        b.setSingleLine(false); b.minLines = 6; b.gravity = Gravity.TOP
        val ab = AlertDialog.Builder(this).setTitle(if (n == null) "Nueva nota" else "Editar nota").setView(v)
            .setPositiveButton("Guardar") { _, _ -> act("Guardada") { Api.noteSave(n?.id ?: 0, t.text.toString(), b.text.toString(), n?.pinned ?: false) } }
            .setNegativeButton("Cancelar", null)
        if (n != null) ab.setNeutralButton("Más…") { _, _ ->
            AlertDialog.Builder(this).setTitle(n.title.ifEmpty { "Nota" }).setItems(arrayOf(if (n.pinned) "Quitar de fijadas" else "Fijar arriba", "Copiar texto", "Compartir", "Eliminar")) { _, i ->
                when (i) {
                    0 -> act { Api.noteSave(n.id, n.title, n.body, !n.pinned) }
                    1 -> copy("nota", n.body); 2 -> shareText((n.title + "\n\n" + n.body).trim())
                    else -> AlertDialog.Builder(this).setTitle("Eliminar nota").setMessage("No se puede deshacer.").setPositiveButton("Eliminar") { _, _ -> act("Eliminada") { Api.noteDelete(n.id) } }.setNegativeButton("Cancelar", null).show()
                }
            }.show()
        }
        ab.show()
    }
    override fun fetch(): () -> Unit {
        val l = Api.notes(q)
        return {
            if (l.isEmpty()) empty(if (q.isEmpty()) "Aún no tienes notas." else "Sin resultados.") else for (n in l)
                row(R.drawable.ic_file, n.title.ifEmpty { n.body.lineSequence().firstOrNull().orEmpty().take(60) }, (if (n.pinned) "Fijada · " else "") + dt.format(Date(n.updatedAt)) + "\n" + n.body.replace('\n', ' ').take(120)) { edit(n) }
        }
    }
}

/** Actividad de la cuenta: inicios de sesión correctos y fallidos, para detectar accesos que no son tuyos. */
class LoginsActivity : ToolActivity("Actividad de la cuenta", "Últimos accesos a tu cuenta", "2.29") {
    override fun fetch(): () -> Unit {
        val l = Api.logins()
        return {
            if (l.isEmpty()) empty("Todavía no hay accesos registrados (solo se guardan desde que el servidor tiene la versión 2.29).") else {
                val bad = l.count { !it.ok }
                label(box, if (bad > 0) "$bad intento(s) fallido(s) en este historial. Si no fuiste tú, cambia tu contraseña y cierra las otras sesiones." else "Todo parece normal.", 13f, alpha = .75f, top = 12)
                for (e in l) row(if (e.ok) R.drawable.ic_check else R.drawable.ic_warn, (if (e.ok) "Acceso correcto" else "Intento fallido") + " · " + dt.format(Date(e.ts)), e.ip + " · " + e.ua.ifEmpty { "dispositivo desconocido" })
            }
        }
    }
}
