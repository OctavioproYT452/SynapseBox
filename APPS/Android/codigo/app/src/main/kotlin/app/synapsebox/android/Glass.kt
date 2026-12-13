package app.synapsebox.android

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.drawable.Drawable
import android.view.MotionEvent
import android.view.View
import android.view.animation.DecelerateInterpolator
import android.view.animation.LinearInterpolator
import android.view.animation.OvershootInterpolator
import androidx.core.graphics.ColorUtils
import kotlin.math.cos
import kotlin.math.sin

/** «Cristal líquido» (opcional, Apariencia): fondo animado, tarjetas translúcidas con brillo y animaciones suaves. Desactivado por defecto. */
object Glass {
    val on get() = Prefs.glass
    val anim get() = Prefs.glass && Prefs.glassAnim
    fun a(color: Int, alpha: Int) = ColorUtils.setAlphaComponent(color, alpha)
    /** Tercer color del fondo: el acento girado en el círculo cromático. */
    fun shift(color: Int, deg: Float): Int { val h = FloatArray(3); Color.colorToHSV(color, h); h[0] = (h[0] + deg) % 360f; return Color.HSVToColor(h) }
}

/** Fondo «aurora»: manchas de color del acento que se desplazan despacio. Solo se anima mientras la pantalla es visible. */
class AuroraDrawable(private val ctx: Context) : Drawable() {
    private val night = Look.nightFor(ctx)
    private val base = Paint().apply { color = if (night) 0xFF070A12.toInt() else 0xFFEAEEF9.toInt() } // el cristal necesita algo de color detrás: ni siquiera con AMOLED es negro puro
    private val p = Paint(Paint.ANTI_ALIAS_FLAG)
    private val cols: IntArray
    private var shaders: Array<RadialGradient?> = arrayOfNulls(3)
    private var rad = 0f
    private var t = 0f
    private var anim: ValueAnimator? = null

    init { val (c1, c2) = Look.colors(ctx); cols = intArrayOf(c1, c2, Glass.shift(c1, 70f)) }

    override fun onBoundsChange(b: Rect) {
        rad = maxOf(b.width(), b.height()) * .5f
        if (rad <= 0f) return
        shaders = Array(3) { RadialGradient(0f, 0f, rad, Glass.a(cols[it], if (night) 0xC8 else 0xA0), Glass.a(cols[it], 0), Shader.TileMode.CLAMP) }
    }

    override fun draw(c: Canvas) {
        val b = bounds; c.drawRect(b, base)
        val w = b.width().toFloat(); val h = b.height().toFloat(); if (w <= 0f || h <= 0f) return
        for (i in 0..2) {
            val ph = t * 6.2831855f // una vuelta completa por ciclo: el bucle no da saltos
            val x = w * (.5f + .36f * sin(ph + i * 2.1f)); val y = h * (.5f + .36f * cos(ph * (1 + i % 2) + i * 1.7f))
            p.shader = shaders[i]; c.save(); c.translate(x, y); c.drawCircle(0f, 0f, rad, p); c.restore()
        }
    }

    override fun setVisible(visible: Boolean, restart: Boolean): Boolean {
        val r = super.setVisible(visible, restart)
        if (visible && Glass.anim) start() else stop()
        return r
    }
    private fun start() {
        if (anim != null) return
        anim = ValueAnimator.ofFloat(0f, 1f).apply { duration = 36000; repeatCount = ValueAnimator.INFINITE; interpolator = LinearInterpolator(); addUpdateListener { t = it.animatedValue as Float; invalidateSelf() }; start() }
    }
    private fun stop() { anim?.cancel(); anim = null }

    override fun setAlpha(a: Int) {}
    override fun setColorFilter(f: ColorFilter?) {}
    @Suppress("OVERRIDE_DEPRECATION") override fun getOpacity() = PixelFormat.OPAQUE
}

/** Panel de cristal: relleno translúcido, brillo superior en degradado y borde con reflejo. */
class GlassDrawable(private val ctx: Context, private val radius: Float) : Drawable() {
    private val night = Look.nightFor(ctx)
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val sheen = Paint(Paint.ANTI_ALIAS_FLAG)
    private val edge = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = ctx.resources.displayMetrics.density * 1f }
    private val r = RectF()
    private val white = 0xFFFFFFFF.toInt()

    override fun onBoundsChange(b: Rect) {
        val w = b.width().toFloat(); val h = b.height().toFloat(); if (w <= 0f || h <= 0f) return
        val c1 = Look.colors(ctx).first
        fill.color = Glass.a(white, if (night) 0x12 else 0x8C)
        sheen.shader = LinearGradient(0f, 0f, 0f, h, intArrayOf(Glass.a(white, if (night) 0x26 else 0x70), Glass.a(c1, if (night) 0x14 else 0x10), 0x00FFFFFF), floatArrayOf(0f, .35f, 1f), Shader.TileMode.CLAMP)
        edge.shader = LinearGradient(0f, 0f, w, h, intArrayOf(Glass.a(white, if (night) 0x78 else 0xD0), Glass.a(white, 0x0C), Glass.a(white, if (night) 0x40 else 0x90)), floatArrayOf(0f, .5f, 1f), Shader.TileMode.CLAMP)
    }
    override fun draw(c: Canvas) {
        val b = bounds; val s = edge.strokeWidth / 2
        r.set(b.left + s, b.top + s, b.right - s, b.bottom - s)
        c.drawRoundRect(r, radius, radius, fill); c.drawRoundRect(r, radius, radius, sheen); c.drawRoundRect(r, radius, radius, edge)
    }
    override fun setAlpha(a: Int) {}
    override fun setColorFilter(f: ColorFilter?) {}
    @Suppress("OVERRIDE_DEPRECATION") override fun getOpacity() = PixelFormat.TRANSLUCENT
}

/** Entrada suave (aparece y sube un poco), escalonada según el orden. */
fun View.glassEnter(order: Int) {
    if (!Glass.anim) return
    alpha = 0f; translationY = context.px(18).toFloat()
    animate().alpha(1f).translationY(0f).setStartDelay(minOf(order, 8) * 45L).setDuration(420).setInterpolator(DecelerateInterpolator(1.8f)).start()
}

/** Al pulsar, el elemento se encoge un poco y vuelve con un pequeño rebote. */
@android.annotation.SuppressLint("ClickableViewAccessibility")
fun View.glassPress() {
    if (!Glass.anim) return
    setOnTouchListener { v, e ->
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> v.animate().scaleX(.96f).scaleY(.96f).setDuration(110).setInterpolator(DecelerateInterpolator()).start()
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> v.animate().scaleX(1f).scaleY(1f).setDuration(260).setInterpolator(OvershootInterpolator(2.2f)).start()
        }
        false
    }
}
