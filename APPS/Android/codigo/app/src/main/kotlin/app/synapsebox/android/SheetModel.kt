package app.synapsebox.android

/** Formato de una celda. Colores en ARGB; 0 = sin color. `a`: ' ' automática, 'l', 'c' o 'r'. */
class CellStyle(var b: Boolean = false, var i: Boolean = false, var u: Boolean = false, var a: Char = ' ', var fg: Int = 0, var bg: Int = 0) {
    fun isEmpty() = !b && !i && !u && a == ' ' && fg == 0 && bg == 0
    fun copy() = CellStyle(b, i, u, a, fg, bg)
}

/**
 * Datos de la hoja en memoria, en forma «dispersa» (solo las celdas con contenido): una hoja de 2000 × 200 vacía no gasta nada,
 * y todo (fórmulas, orden, pegado) trabaja únicamente sobre las celdas que existen. Los valores calculados se guardan en una caché que se
 * vacía al editar y se rellena sola, solo con las celdas que se dibujan o se piden.
 */
class SheetModel {
    companion object { const val K = 1000; const val MAXR = 2000; const val MAXC = 200; const val UNDO = 25 }

    val cells = HashMap<Int, String>()
    val styles = HashMap<Int, CellStyle>()
    var rows = 60; var cols = 26
    private val cache = HashMap<Int, Any>()
    private val getter: (Int, Int) -> String = { r, c -> cells[r * K + c] ?: "" }
    private class Snap(val cells: HashMap<Int, String>, val styles: HashMap<Int, CellStyle>, val rows: Int, val cols: Int)
    private val undoS = ArrayList<Snap>(); private val redoS = ArrayList<Snap>()

    fun get(r: Int, c: Int): String = cells[r * K + c] ?: ""
    fun invalidate() { cache.clear() }
    fun value(r: Int, c: Int): Any = SheetEngine.value(getter, r, c, cache)
    /** Texto que se ve en la celda (vacío si no hay nada). */
    fun shown(r: Int, c: Int): String { val raw = cells[r * K + c] ?: return ""; return if (raw.isEmpty()) "" else SheetEngine.show(value(r, c)) }
    fun styleAt(r: Int, c: Int): CellStyle? = styles[r * K + c]
    private fun grow(r: Int, c: Int) { if (r >= rows) rows = minOf(MAXR, r + 1); if (c >= cols) cols = minOf(MAXC, c + 1) }
    private fun put(r: Int, c: Int, v: String) { val k = r * K + c; if (v.isEmpty()) cells.remove(k) else cells[k] = v }
    fun set(r: Int, c: Int, v: String) { if (r !in 0 until MAXR || c !in 0 until MAXC) return; put(r, c, v); grow(r, c); cache.clear() }

    // ---------- deshacer / rehacer ----------
    private fun snapshot() = Snap(HashMap(cells), HashMap<Int, CellStyle>().also { m -> for ((k, v) in styles) m[k] = v.copy() }, rows, cols)
    private fun restore(s: Snap) { cells.clear(); cells.putAll(s.cells); styles.clear(); styles.putAll(s.styles); rows = s.rows; cols = s.cols; cache.clear() }
    /** Llamar antes de cada cambio que se pueda deshacer. */
    fun snap() { undoS.add(snapshot()); if (undoS.size > (if (cells.size > 20000) 5 else UNDO)) undoS.removeAt(0); redoS.clear() }
    fun undo(): Boolean { val s = undoS.removeLastOrNull() ?: return false; redoS.add(snapshot()); restore(s); return true }
    fun redo(): Boolean { val s = redoS.removeLastOrNull() ?: return false; undoS.add(snapshot()); restore(s); return true }

    // ---------- formato y borrado ----------
    fun format(r0: Int, c0: Int, r1: Int, c1: Int, f: (CellStyle) -> Unit) {
        // en un rango enorme (columna o fila entera) solo se tocan las celdas que ya tienen contenido o formato
        val big = (r1 - r0 + 1).toLong() * (c1 - c0 + 1) > 5000
        if (big) { val keys = HashSet<Int>(); keys.addAll(cells.keys); keys.addAll(styles.keys); for (k in keys) { val r = k / K; val c = k % K; if (r in r0..r1 && c in c0..c1) f(styles.getOrPut(k) { CellStyle() }) } }
        else for (r in r0..r1) for (c in c0..c1) f(styles.getOrPut(r * K + c) { CellStyle() })
        styles.entries.removeAll { it.value.isEmpty() }
    }
    fun clear(r0: Int, c0: Int, r1: Int, c1: Int, onlyStyle: Boolean) {
        val keys = if ((r1 - r0 + 1).toLong() * (c1 - c0 + 1) > 5000) (cells.keys + styles.keys).toSet() else (r0..r1).flatMap { r -> (c0..c1).map { r * K + it } }
        for (k in keys) { val r = k / K; val c = k % K; if (r in r0..r1 && c in c0..c1) { if (!onlyStyle) cells.remove(k); styles.remove(k) } }
        cache.clear()
    }
    fun isEmptyRange(r0: Int, c0: Int, r1: Int, c1: Int) = cells.keys.none { val r = it / K; val c = it % K; r in r0..r1 && c in c0..c1 }

    // ---------- filas y columnas ----------
    private fun <T> remap(m: HashMap<Int, T>, f: (Int, Int) -> Int): HashMap<Int, T> { val o = HashMap<Int, T>(m.size * 2); for ((k, v) in m) { val n = f(k / K, k % K); if (n >= 0) o[n] = v }; return o }
    private fun apply(f: (Int, Int) -> Int) { val c = remap(cells, f); val s = remap(styles, f); cells.clear(); cells.putAll(c); styles.clear(); styles.putAll(s); cache.clear() }
    /** Reajusta las referencias de todas las fórmulas cuando se mueven filas o columnas (como Excel). */
    private fun fixRefs(map: (Int, Int) -> Pair<Int, Int>?) {
        for ((k, v) in cells.entries.toList()) if (v.startsWith("=")) cells[k] = SheetEngine.rewrite(v) { r, c, _, _ -> map(r, c) }
        cache.clear()
    }
    fun insertRows(at: Int, n: Int) { if (rows + n > MAXR) return; apply { r, c -> (if (r >= at) r + n else r) * K + c }; rows += n; fixRefs { r, c -> (if (r >= at) r + n else r) to c } }
    fun deleteRows(at: Int, n: Int) { apply { r, c -> if (r in at until at + n) -1 else (if (r >= at + n) r - n else r) * K + c }; rows = maxOf(20, rows - n); fixRefs { r, c -> if (r in at until at + n) null else (if (r >= at + n) r - n else r) to c } }
    fun insertCols(at: Int, n: Int) { if (cols + n > MAXC) return; apply { r, c -> r * K + (if (c >= at) c + n else c) }; cols += n; fixRefs { r, c -> r to (if (c >= at) c + n else c) } }
    fun deleteCols(at: Int, n: Int) { apply { r, c -> if (c in at until at + n) -1 else r * K + (if (c >= at + n) c - n else c) }; cols = maxOf(8, cols - n); fixRefs { r, c -> if (c in at until at + n) null else r to (if (c >= at + n) c - n else c) } }

    // ---------- rellenar, buscar y reemplazar ----------
    private fun shifted(f: String, dr: Int, dc: Int) = SheetEngine.rewrite(f) { r, c, ar, ac -> (if (ar) r else r + dr) to (if (ac) c else c + dc) }
    /** Rellenar hacia abajo / a la derecha: copia la primera fila (o columna) del rango; las fórmulas ajustan sus referencias relativas. */
    fun fill(r0: Int, c0: Int, r1: Int, c1: Int, down: Boolean) {
        if (down) for (c in c0..c1) for (r in r0 + 1..r1) copyCell(r0, c, r, c, r - r0, 0)
        else for (r in r0..r1) for (c in c0 + 1..c1) copyCell(r, c0, r, c, 0, c - c0)
        cache.clear()
    }
    private fun copyCell(sr: Int, sc: Int, dr: Int, dc: Int, shR: Int, shC: Int) {
        val v = get(sr, sc); put(dr, dc, if (v.startsWith("=")) shifted(v, shR, shC) else v); grow(dr, dc)
        val st = styles[sr * K + sc]; if (st != null) styles[dr * K + dc] = st.copy() else styles.remove(dr * K + dc)
    }
    /** Serie numérica hacia abajo con el paso de las dos primeras celdas (o 1 si solo hay una). Si no son números, copia. */
    fun series(r0: Int, c0: Int, r1: Int, c1: Int) {
        for (c in c0..c1) {
            val a = value(r0, c) as? Double; val b = if (r1 > r0) value(r0 + 1, c) as? Double else null
            if (a == null || get(r0, c).startsWith("=")) { fill(r0, c, r1, c, true); continue }
            val step = if (b != null && r1 > r0 + 1) b - a else 1.0
            for (r in r0 + 1..r1) { if (r == r0 + 1 && b != null && r1 > r0 + 1) continue; put(r, c, SheetEngine.show(a + step * (r - r0))); grow(r, c) }
        }
        cache.clear()
    }
    /** Siguiente celda (en orden de filas) cuyo texto o valor contiene `q`, después de (r, c); da la vuelta al llegar al final. */
    fun find(q: String, r: Int, c: Int): Pair<Int, Int>? {
        if (q.isEmpty()) return null
        val ql = q.lowercase(); val keys = cells.keys.sorted(); val start = r * K + c
        val hit = { k: Int -> (cells[k] ?: "").lowercase().contains(ql) || shown(k / K, k % K).lowercase().contains(ql) }
        val k = keys.firstOrNull { it > start && hit(it) } ?: keys.firstOrNull { it <= start && hit(it) } ?: return null
        return (k / K) to (k % K)
    }
    fun replaceAll(q: String, with: String): Int {
        if (q.isEmpty()) return 0
        var n = 0; for ((k, v) in cells.entries.toList()) if (v.contains(q, ignoreCase = true)) { cells[k] = v.replace(q, with, ignoreCase = true); n++ }
        cache.clear(); return n
    }

    /** Ordena las filas r0..r1 por la columna `col` (números como números, el resto como texto), moviendo también los formatos. */
    fun sortRows(r0: Int, r1: Int, col: Int, dir: Int) {
        val idx = (r0..r1).toList()
        val keys = idx.associateWith { value(it, col) }
        val order = idx.sortedWith { a, b ->
            val x = keys[a]!!; val y = keys[b]!!
            val ea = get(a, col).isEmpty(); val eb = get(b, col).isEmpty()
            if (ea || eb) (if (ea && eb) 0 else if (ea) 1 else -1)  // las vacías siempre al final
            else dir * (if (x is Double && y is Double) x.compareTo(y) else SheetEngine.show(x).lowercase().compareTo(SheetEngine.show(y).lowercase()))
        }
        val oc = HashMap<Int, String>(); val os = HashMap<Int, CellStyle>()
        for (c in 0 until cols) for ((n, src) in order.withIndex()) { val d = (r0 + n) * K + c; val s = src * K + c; cells[s]?.let { oc[d] = it }; styles[s]?.let { os[d] = it } }
        for (r in r0..r1) for (c in 0 until cols) { cells.remove(r * K + c); styles.remove(r * K + c) }
        cells.putAll(oc); styles.putAll(os); cache.clear()
    }

    // ---------- fórmulas, copiar y pegar ----------
    /** Autosuma: con un rango de una columna pone el total debajo; con una celda suma los números que tiene encima. Devuelve la celda escrita. */
    fun autosum(r0: Int, c0: Int, r1: Int, c1: Int): Pair<Int, Int>? {
        val col = SheetEngine.colName(c0)
        if (r1 > r0 && c0 == c1 && r1 + 1 < MAXR) { set(r1 + 1, c0, "=SUM($col${r0 + 1}:$col${r1 + 1})"); return (r1 + 1) to c0 }
        var r = r0 - 1; while (r >= 0 && value(r, c0) is Double) r--
        if (r == r0 - 1) return null
        set(r0, c0, "=SUM($col${r + 2}:$col$r0)"); return r0 to c0
    }
    fun toTsv(r0: Int, c0: Int, r1: Int, c1: Int): String = (r0..r1).joinToString("\n") { r -> (c0..c1).joinToString("\t") { c -> get(r, c) } }
    fun pasteTsv(r: Int, c: Int, text: String): Pair<Int, Int> {
        var mr = r; var mc = c
        for ((i, line) in text.trimEnd('\n', '\r').split("\n").withIndex()) for ((j, v) in line.trimEnd('\r').split("\t").withIndex()) { if (r + i < MAXR && c + j < MAXC) { put(r + i, c + j, v); grow(r + i, c + j); mr = maxOf(mr, r + i); mc = maxOf(mc, c + j) } }
        cache.clear(); return mr to mc
    }

    // ---------- tamaño usado ----------
    fun usedRows(): Int { var m = -1; for (k in cells.keys) m = maxOf(m, k / K); return m + 1 }
    fun usedCols(): Int { var m = -1; for (k in cells.keys) m = maxOf(m, k % K); return m + 1 }
}
