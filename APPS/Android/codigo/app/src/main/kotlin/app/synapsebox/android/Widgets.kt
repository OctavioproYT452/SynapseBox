package app.synapsebox.android

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import android.widget.RemoteViews
import java.text.DateFormat
import java.util.Date
import kotlin.math.sqrt

/** Colores y fondos de los widgets: siguen el tema de la app (modo claro/oscuro, AMOLED, acento y esquinas) y, si se activa, el cristal. */
object WidgetArt {
    class Pal(val night: Boolean, val c1: Int, val c2: Int, val text: Int, val sub: Int, val glass: Boolean) { val accent get() = if (night) c1 else c2 }

    fun pal(c: Context): Pal {
        Prefs.init(c); val night = Look.nightFor(c); val (c1, c2) = Look.colors(c)
        return Pal(night, c1, c2, if (night) 0xFFF1F1F6.toInt() else 0xFF17171C.toInt(), if (night) 0xB3F1F1F6.toInt() else 0xB317171C.toInt(), Prefs.widgetGlass)
    }

    /** Tamaño del widget en dp (según lo que pida el launcher). */
    fun size(m: AppWidgetManager, id: Int): Pair<Int, Int> {
        val o = m.getAppWidgetOptions(id)
        return maxOf(110, o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 250)) to maxOf(60, o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, 110))
    }

    /** Fondo redondeado del widget como imagen (los widgets no pueden usar formas con color dinámico). Se reduce si es muy grande para no pasar del límite de memoria. */
    fun bg(c: Context, wDp: Int, hDp: Int): Bitmap {
        val p = pal(c); val d = c.resources.displayMetrics.density
        val f = minOf(1f, sqrt(180_000f / (wDp * d * hDp * d)))
        val w = (wDp * d * f).toInt().coerceAtLeast(40); val h = (hDp * d * f).toInt().coerceAtLeast(40)
        val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888); val cv = Canvas(bmp)
        val rad = Look.radius(c, 22) * f; val white = 0xFFFFFFFF.toInt(); val sw = maxOf(1f, 1.2f * d * f)
        val r = RectF(sw / 2, sw / 2, w - sw / 2, h - sw / 2); val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        if (!p.glass) {
            paint.color = if (Look.black(c) || (p.night && Prefs.amoled)) 0xFF000000.toInt() else if (p.night) 0xFF1C1C22.toInt() else 0xFFF2F3F8.toInt()
            cv.drawRoundRect(r, rad, rad, paint)
            paint.shader = null; paint.style = Paint.Style.STROKE; paint.strokeWidth = sw; paint.color = Glass.a(p.accent, 0x70); cv.drawRoundRect(r, rad, rad, paint)
        } else { // cristal: velo translúcido + tinte del acento + brillo superior + borde con reflejo
            paint.color = if (p.night) Glass.a(0xFF0B0D14.toInt(), 0x80) else Glass.a(white, 0xA0); cv.drawRoundRect(r, rad, rad, paint)
            paint.shader = LinearGradient(0f, 0f, w.toFloat(), h.toFloat(), Glass.a(p.c1, 0x55), Glass.a(p.c2, 0x22), Shader.TileMode.CLAMP); cv.drawRoundRect(r, rad, rad, paint)
            paint.shader = LinearGradient(0f, 0f, 0f, h.toFloat(), intArrayOf(Glass.a(white, if (p.night) 0x40 else 0x90), Glass.a(white, 0x00)), floatArrayOf(0f, .55f), Shader.TileMode.CLAMP); cv.drawRoundRect(r, rad, rad, paint)
            paint.shader = LinearGradient(0f, 0f, w.toFloat(), h.toFloat(), intArrayOf(Glass.a(white, if (p.night) 0xA0 else 0xE0), Glass.a(white, 0x14), Glass.a(white, if (p.night) 0x60 else 0xA0)), floatArrayOf(0f, .55f, 1f), Shader.TileMode.CLAMP)
            paint.style = Paint.Style.STROKE; paint.strokeWidth = sw; cv.drawRoundRect(r, rad, rad, paint)
        }
        return bmp
    }

    /** Píldora de color para los botones del widget. */
    fun pill(c: Context, color: Int): Bitmap {
        val bmp = Bitmap.createBitmap(280, 72, Bitmap.Config.ARGB_8888)
        Canvas(bmp).drawRoundRect(RectF(0f, 0f, 280f, 72f), 36f, 36f, Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = Glass.a(color, if (Prefs.widgetGlass) 0xD8 else 0xFF) })
        return bmp
    }

    fun open(c: Context, cls: Class<*>?, code: Int): PendingIntent {
        val i = if (cls == null) (c.packageManager.getLaunchIntentForPackage(c.packageName) ?: Intent()) else Intent(c, cls)
        return PendingIntent.getActivity(c, code, i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
    fun syncIntent(c: Context): PendingIntent =
        PendingIntent.getBroadcast(c, 77, Intent(c, SyncWidget::class.java).setAction(SyncWidget.ACT_SYNC), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
}

object Widgets {
    /** Vuelve a dibujar todos los widgets (al cambiar el tema o el estado de sincronización). */
    fun refresh(c: Context) {
        try {
            val ctx = c.applicationContext; val m = AppWidgetManager.getInstance(ctx)
            for (id in m.getAppWidgetIds(ComponentName(ctx, SyncWidget::class.java))) SyncWidget.update(ctx, m, id)
            for (id in m.getAppWidgetIds(ComponentName(ctx, QuickWidget::class.java))) QuickWidget.update(ctx, m, id)
        } catch (e: Exception) { }
    }
}

/** Widget de estado: última sincronización y botón «Sincronizar ahora». */
class SyncWidget : AppWidgetProvider() {
    companion object {
        const val ACT_SYNC = "app.synapsebox.android.WIDGET_SYNC"
        fun update(c: Context, m: AppWidgetManager, id: Int) {
            val p = WidgetArt.pal(c); val (w, h) = WidgetArt.size(m, id); val v = RemoteViews(c.packageName, R.layout.widget_sync)
            v.setImageViewBitmap(R.id.w_bg, WidgetArt.bg(c, w, h))
            v.setTextColor(R.id.w_title, p.accent); v.setTextColor(R.id.w_status, p.text); v.setTextColor(R.id.w_last, p.sub)
            v.setInt(R.id.w_icon, "setColorFilter", p.accent)
            val logged = Prefs.token != null
            v.setTextViewText(R.id.w_status, if (!logged) "Inicia sesión en la app para sincronizar" else Prefs.status)
            v.setTextViewText(R.id.w_last, if (logged && Prefs.lastSync > 0) "Última vez: " + DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT).format(Date(Prefs.lastSync)) else "")
            v.setImageViewBitmap(R.id.w_pill, WidgetArt.pill(c, p.c2))
            v.setViewVisibility(R.id.w_btn, if (logged) android.view.View.VISIBLE else android.view.View.GONE)
            v.setOnClickPendingIntent(R.id.w_btn, WidgetArt.syncIntent(c))
            v.setOnClickPendingIntent(R.id.w_top, WidgetArt.open(c, null, 70))
            m.updateAppWidget(id, v)
        }
    }
    override fun onUpdate(c: Context, m: AppWidgetManager, ids: IntArray) { ids.forEach { update(c, m, it) } }
    override fun onAppWidgetOptionsChanged(c: Context, m: AppWidgetManager, id: Int, o: android.os.Bundle) { update(c, m, id) }
    override fun onReceive(c: Context, i: Intent) {
        if (i.action == ACT_SYNC) { Prefs.init(c); if (Prefs.token != null) SyncScheduler.now(c); Widgets.refresh(c) } else super.onReceive(c, i)
    }
}

/** Widget de accesos rápidos: sincronizar, explorar, documentos y notas. */
class QuickWidget : AppWidgetProvider() {
    companion object {
        fun update(c: Context, m: AppWidgetManager, id: Int) {
            val p = WidgetArt.pal(c); val (w, h) = WidgetArt.size(m, id); val v = RemoteViews(c.packageName, R.layout.widget_quick)
            v.setImageViewBitmap(R.id.q_bg, WidgetArt.bg(c, w, h))
            val cells = listOf(
                Triple(R.id.q1, R.id.q1i to R.id.q1t, WidgetArt.syncIntent(c)),
                Triple(R.id.q2, R.id.q2i to R.id.q2t, WidgetArt.open(c, ExploreActivity::class.java, 71)),
                Triple(R.id.q3, R.id.q3i to R.id.q3t, WidgetArt.open(c, DocsActivity::class.java, 72)),
                Triple(R.id.q4, R.id.q4i to R.id.q4t, WidgetArt.open(c, NotesActivity::class.java, 73)),
            )
            for ((cell, it, pi) in cells) { v.setInt(it.first, "setColorFilter", p.accent); v.setTextColor(it.second, p.text); v.setOnClickPendingIntent(cell, pi) }
            m.updateAppWidget(id, v)
        }
    }
    override fun onUpdate(c: Context, m: AppWidgetManager, ids: IntArray) { ids.forEach { update(c, m, it) } }
    override fun onAppWidgetOptionsChanged(c: Context, m: AppWidgetManager, id: Int, o: android.os.Bundle) { update(c, m, id) }
}
