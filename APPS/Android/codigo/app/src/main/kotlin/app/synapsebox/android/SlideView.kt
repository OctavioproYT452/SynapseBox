package app.synapsebox.android

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.view.MotionEvent
import android.view.View

class Slide(var layout: String, var title: String, var body: String, var body2: String)

/** Dibuja una diapositiva con la misma geometría (en cm sobre una página de 28 × 15,75) que usa el servidor al exportar. */
class SlideView(ctx: Context, var theme: Api.Theme, var layouts: List<Api.SlideLayout>, var slide: Slide, var onField: ((String) -> Unit)? = null) : View(ctx) {
    private val p = Paint(Paint.ANTI_ALIAS_FLAG)
    private val tp = TextPaint(Paint.ANTI_ALIAS_FLAG)
    private val PT = 0.0352778f

    override fun onMeasure(w: Int, h: Int) {
        val width = MeasureSpec.getSize(w).let { if (it == 0) 600 else it }
        setMeasuredDimension(width, (width * 15.75f / 28f).toInt())
    }
    private fun lay() = layouts.firstOrNull { it.key == slide.layout } ?: layouts.firstOrNull { it.key == "content" } ?: layouts.first()
    private fun face(): Typeface = when {
        theme.font.contains("Georgia") || theme.font.contains("Times") -> Typeface.SERIF
        theme.font.contains("Courier") -> Typeface.MONOSPACE
        else -> Typeface.SANS_SERIF
    }
    private fun fields(): List<Triple<String, Api.Geo, String>> { val l = lay(); val o = ArrayList<Triple<String, Api.Geo, String>>(); o.add(Triple("title", l.t, slide.title)); l.b?.let { o.add(Triple("body", it, slide.body)) }; l.c?.let { o.add(Triple("body2", it, slide.body2)) }; return o }

    override fun onDraw(c: Canvas) {
        val u = width / 28f; val l = lay()
        p.color = if (l.sec) theme.accent else theme.bg; c.drawRect(0f, 0f, width.toFloat(), height.toFloat(), p)
        if (!l.sec) {
            p.color = theme.accent
            when (theme.deco) { "top" -> c.drawRect(0f, 0f, 28 * u, .6f * u, p); "left" -> c.drawRect(0f, 0f, .7f * u, 15.75f * u, p); "bottom" -> c.drawRect(0f, 15.1f * u, 28 * u, 15.75f * u, p) }
        }
        for ((name, g, raw) in fields()) {
            tp.typeface = Typeface.create(face(), if (g.bold) Typeface.BOLD else Typeface.NORMAL)
            tp.textSize = g.pt * PT * u
            tp.color = if (name == "title") (if (l.sec) 0xFFFFFFFF.toInt() else theme.title) else theme.text
            val pad = .2f * u; val w = ((g.w * u) - 2 * pad).toInt().coerceAtLeast(1)
            val shown = if (raw.isBlank()) "" else raw.lines().filter { it.isNotBlank() }.joinToString("\n") { if (g.bul) "• " + it.trimStart('-', '•', '*', ' ') else it }
            val text = shown.ifEmpty { if (onField != null) (if (name == "title") "Toca para añadir título" else "Toca para añadir texto") else "" }
            if (shown.isEmpty()) tp.alpha = 90
            val sl = StaticLayout.Builder.obtain(text, 0, text.length, tp, w).setAlignment(if (g.center) Layout.Alignment.ALIGN_CENTER else Layout.Alignment.ALIGN_NORMAL).build()
            val top = if (name == "title") g.y * u + ((g.h * u - sl.height) / 2f).coerceAtLeast(0f) else g.y * u + pad
            c.save(); c.clipRect(g.x * u, g.y * u, (g.x + g.w) * u, (g.y + g.h) * u); c.translate(g.x * u + pad, top); sl.draw(c); c.restore()
            tp.alpha = 255
        }
    }
    override fun onTouchEvent(e: MotionEvent): Boolean {
        val cb = onField ?: return super.onTouchEvent(e)
        if (e.action == MotionEvent.ACTION_UP) {
            val u = width / 28f
            val hit = fields().firstOrNull { (_, g, _) -> e.x >= g.x * u && e.x <= (g.x + g.w) * u && e.y >= g.y * u && e.y <= (g.y + g.h) * u }
            hit?.let { cb(it.first) }; performClick()
        }
        return true
    }
    override fun performClick(): Boolean = super.performClick()
}
