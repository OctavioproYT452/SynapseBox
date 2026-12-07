package app.synapsebox.android

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.widget.OverScroller

/**
 * Cuadrícula de hoja de cálculo dibujada directamente en un Canvas, como hacen Excel y Hojas de cálculo en el móvil:
 * solo se dibujan las celdas que caben en pantalla (unas 100), así que da igual que la hoja tenga 20 o 400 000 celdas.
 * Desplazamiento con inercia, zoom con dos dedos, cabeceras fijas, rango arrastrando tras una pulsación larga
 * y la hoja crece sola al llegar al final (hasta 2000 filas × 200 columnas, el límite del servidor).
 */
class SheetView(ctx: Context, private val m: SheetModel, private val accent: Int, private val ink: Int, private val paper: Int) : View(ctx) {
    var ar = 0; var ac = 0; var er = 0; var ec = 0
    var onSelect: (() -> Unit)? = null
    var onEdit: (() -> Unit)? = null

    private val d = ctx.resources.displayMetrics.density
    private var zoom = 1f
    private var ox = 0; private var oy = 0
    private var extending = false
    private val scroller = OverScroller(ctx)
    private val cellW get() = 92f * d * zoom
    private val cellH get() = 36f * d * zoom
    private val headW get() = 44f * d
    private val headH get() = 28f * d
    private val tp = Paint(Paint.ANTI_ALIAS_FLAG)
    private val fp = Paint()
    private val lp = Paint().apply { strokeWidth = 1f; color = 0x33888888 }
    private val faces = arrayOf(Typeface.DEFAULT, Typeface.DEFAULT_BOLD, Typeface.create(Typeface.DEFAULT, Typeface.ITALIC), Typeface.create(Typeface.DEFAULT, Typeface.BOLD_ITALIC))
    private val lines = FloatArray(4 * 200)
    private val headBg = if (Look.isNight(ctx)) 0xFF2A2F3A.toInt() else 0xFFE9ECF1.toInt()

    private fun contentW() = m.cols * cellW
    private fun contentH() = m.rows * cellH
    private fun maxX() = (contentW() - (width - headW)).toInt().coerceAtLeast(0)
    private fun maxY() = (contentH() - (height - headH)).toInt().coerceAtLeast(0)
    private fun clamp() { ox = ox.coerceIn(0, maxX()); oy = oy.coerceIn(0, maxY()) }
    /** Al acercarse al final se añaden filas y columnas, como en Excel. */
    private fun extend() {
        if (oy > maxY() - cellH * 4 && m.rows < SheetModel.MAXR) m.rows = minOf(SheetModel.MAXR, m.rows + 30)
        if (ox > maxX() - cellW * 2 && m.cols < SheetModel.MAXC) m.cols = minOf(SheetModel.MAXC, m.cols + 6)
    }

    // ---------- selección ----------
    fun rect() = intArrayOf(minOf(ar, er), minOf(ac, ec), maxOf(ar, er), maxOf(ac, ec))
    fun select(r: Int, c: Int, extendSel: Boolean = false) {
        val rr = r.coerceIn(0, m.rows - 1); val cc = c.coerceIn(0, m.cols - 1)
        if (extendSel) { er = rr; ec = cc } else { ar = rr; ac = cc; er = rr; ec = cc }
        ensureVisible(if (extendSel) er else ar, if (extendSel) ec else ac); onSelect?.invoke(); invalidate()
    }
    fun move(dr: Int, dc: Int) = select(ar + dr, ac + dc)
    fun ensureVisible(r: Int, c: Int) {
        val x0 = c * cellW; val x1 = x0 + cellW; val y0 = r * cellH; val y1 = y0 + cellH
        if (x0 < ox) ox = x0.toInt() else if (x1 > ox + width - headW) ox = (x1 - (width - headW)).toInt()
        if (y0 < oy) oy = y0.toInt() else if (y1 > oy + height - headH) oy = (y1 - (height - headH)).toInt()
        clamp()
    }
    private fun colAt(x: Float) = ((x - headW + ox) / cellW).toInt().coerceIn(0, m.cols - 1)
    private fun rowAt(y: Float) = ((y - headH + oy) / cellH).toInt().coerceIn(0, m.rows - 1)

    // ---------- gestos ----------
    private val gd = GestureDetector(ctx, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(e: MotionEvent): Boolean { scroller.forceFinished(true); return true }
        override fun onScroll(a: MotionEvent?, b: MotionEvent, dx: Float, dy: Float): Boolean {
            if (extending) return true
            ox += dx.toInt(); oy += dy.toInt(); extend(); clamp(); invalidate(); return true
        }
        override fun onFling(a: MotionEvent?, b: MotionEvent, vx: Float, vy: Float): Boolean {
            if (extending) return true
            scroller.fling(ox, oy, -vx.toInt(), -vy.toInt(), 0, maxX() + (cellW * 40).toInt(), 0, maxY() + (cellH * 200).toInt()); postInvalidateOnAnimation(); return true
        }
        override fun onSingleTapUp(e: MotionEvent): Boolean { tap(e.x, e.y); return true }
        override fun onDoubleTap(e: MotionEvent): Boolean { if (e.x > headW && e.y > headH) { tap(e.x, e.y); onEdit?.invoke() }; return true }
        override fun onLongPress(e: MotionEvent) { if (e.x > headW && e.y > headH) { tap(e.x, e.y); extending = true; performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS) } }
    })
    private val sd = ScaleGestureDetector(ctx, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
        override fun onScale(s: ScaleGestureDetector): Boolean {
            val old = zoom; zoom = (zoom * s.scaleFactor).coerceIn(.5f, 2.2f); val k = zoom / old
            ox = ((ox + s.focusX - headW) * k - (s.focusX - headW)).toInt(); oy = ((oy + s.focusY - headH) * k - (s.focusY - headH)).toInt(); clamp(); invalidate(); return true
        }
    })
    private fun tap(x: Float, y: Float) {
        val usedR = maxOf(m.usedRows(), 1); val usedC = maxOf(m.usedCols(), 1)
        when {
            x < headW && y < headH -> { ar = 0; ac = 0; er = usedR - 1; ec = usedC - 1; onSelect?.invoke(); invalidate() }          // esquina: todo
            y < headH -> { val c = colAt(x); ar = 0; ac = c; er = maxOf(usedR - 1, 0); ec = c; onSelect?.invoke(); invalidate() } // cabecera de columna
            x < headW -> { val r = rowAt(y); ar = r; ac = 0; er = r; ec = maxOf(usedC - 1, 0); onSelect?.invoke(); invalidate() } // cabecera de fila
            else -> select(rowAt(y), colAt(x))
        }
    }
    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (e.actionMasked == MotionEvent.ACTION_DOWN) parent?.requestDisallowInterceptTouchEvent(true)
        if (extending) {
            if (e.actionMasked == MotionEvent.ACTION_MOVE) {
                val edge = 36f * d
                if (e.x > width - edge) ox += (12 * d).toInt() else if (e.x < headW + edge) ox -= (12 * d).toInt()
                if (e.y > height - edge) oy += (12 * d).toInt() else if (e.y < headH + edge) oy -= (12 * d).toInt()
                extend(); clamp(); select(rowAt(e.y), colAt(e.x), true)
            }
            if (e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_CANCEL) extending = false
            return true
        }
        sd.onTouchEvent(e)
        if (!sd.isInProgress) gd.onTouchEvent(e)
        return true
    }
    override fun computeScroll() {
        if (scroller.computeScrollOffset()) { ox = scroller.currX; oy = scroller.currY; extend(); clamp(); postInvalidateOnAnimation() }
    }

    // ---------- dibujo ----------
    override fun onDraw(c: Canvas) {
        val w = width.toFloat(); val h = height.toFloat(); val cw = cellW; val rh = cellH; val hw = headW; val hh = headH
        c.drawColor(paper)
        val c0 = (ox / cw).toInt().coerceAtLeast(0); val c1 = minOf(m.cols - 1, ((ox + w - hw) / cw).toInt())
        val r0 = (oy / rh).toInt().coerceAtLeast(0); val r1 = minOf(m.rows - 1, ((oy + h - hh) / rh).toInt())
        val s = rect()
        tp.textSize = 13f * d * zoom
        val pad = 6f * d
        c.save(); c.clipRect(hw, hh, w, h)
        // rellenos de formato y de selección
        for (r in r0..r1) { val y = hh + r * rh - oy
            for (cc in c0..c1) { val st = m.styleAt(r, cc); val x = hw + cc * cw - ox
                if (st != null && st.bg != 0) { fp.color = st.bg; c.drawRect(x, y, x + cw, y + rh, fp) }
                else if (r in s[0]..s[2] && cc in s[1]..s[3] && !(r == ar && cc == ac)) { fp.color = (accent and 0xFFFFFF) or 0x2E000000; c.drawRect(x, y, x + cw, y + rh, fp) }
            } }
        // líneas
        var n = 0
        for (cc in c0..c1 + 1) { if (n + 4 > lines.size) break; val x = hw + cc * cw - ox; lines[n++] = x; lines[n++] = hh; lines[n++] = x; lines[n++] = h }
        c.drawLines(lines, 0, n, lp); n = 0
        val hl = FloatArray(((r1 - r0 + 2) * 4).coerceAtLeast(4))
        for (r in r0..r1 + 1) { val y = hh + r * rh - oy; hl[n++] = hw; hl[n++] = y; hl[n++] = w; hl[n++] = y }
        c.drawLines(hl, 0, n, lp)
        // texto: solo las celdas con contenido
        for (r in r0..r1) { val y = hh + r * rh - oy
            for (cc in c0..c1) {
                val txt = m.shown(r, cc); if (txt.isEmpty()) continue
                val st = m.styleAt(r, cc); val x = hw + cc * cw - ox
                tp.typeface = faces[(if (st?.b == true) 1 else 0) + (if (st?.i == true) 2 else 0)]; tp.isUnderlineText = st?.u == true
                tp.color = if (st != null && st.fg != 0) st.fg else ink
                val room = cw - 2 * pad
                var shown = txt
                if (tp.measureText(txt) > room) { val k = tp.breakText(txt, true, room - tp.measureText("…"), null); shown = if (k > 0) txt.substring(0, k) + "…" else "" }
                val tw = tp.measureText(shown)
                val al = st?.a ?: ' '
                val tx = when (if (al != ' ') al else if (m.value(r, cc) is Double) 'r' else 'l') { 'r' -> x + cw - pad - tw; 'c' -> x + (cw - tw) / 2; else -> x + pad }
                c.drawText(shown, tx, y + rh / 2 - (tp.ascent() + tp.descent()) / 2, tp)
            } }
        // selección
        val sx0 = hw + s[1] * cw - ox; val sy0 = hh + s[0] * rh - oy; val sx1 = hw + (s[3] + 1) * cw - ox; val sy1 = hh + (s[2] + 1) * rh - oy
        fp.style = Paint.Style.STROKE; fp.strokeWidth = 2f * d; fp.color = accent; c.drawRect(sx0, sy0, sx1, sy1, fp)
        fp.style = Paint.Style.FILL
        c.restore()
        // cabeceras fijas
        fp.color = headBg; c.drawRect(0f, 0f, w, hh, fp); c.drawRect(0f, 0f, hw, h, fp)
        tp.typeface = Typeface.DEFAULT; tp.isUnderlineText = false; tp.textSize = 12f * d * zoom.coerceAtLeast(.8f)
        for (cc in c0..c1) { val x = hw + cc * cw - ox; val on = cc in s[1]..s[3]
            if (on) { fp.color = accent; c.drawRect(x, 0f, x + cw, hh, fp) }
            tp.color = if (on) Color.WHITE else ink; val t = SheetEngine.colName(cc); c.drawText(t, x + (cw - tp.measureText(t)) / 2, hh / 2 - (tp.ascent() + tp.descent()) / 2, tp) }
        for (r in r0..r1) { val y = hh + r * rh - oy; val on = r in s[0]..s[2]
            if (on) { fp.color = accent; c.drawRect(0f, y, hw, y + rh, fp) }
            tp.color = if (on) Color.WHITE else ink; val t = (r + 1).toString(); c.drawText(t, (hw - tp.measureText(t)) / 2, y + rh / 2 - (tp.ascent() + tp.descent()) / 2, tp) }
        fp.color = 0x55888888; c.drawLine(0f, hh, w, hh, fp); c.drawLine(hw, 0f, hw, h, fp)
    }
    override fun performClick(): Boolean = super.performClick()
}
