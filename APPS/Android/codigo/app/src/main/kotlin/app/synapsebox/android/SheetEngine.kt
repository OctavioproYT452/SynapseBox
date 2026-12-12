package app.synapsebox.android

/** Evaluador de fórmulas de la hoja de cálculo (mismo conjunto de funciones que el editor web). */
object SheetEngine {
    fun colName(n: Int): String { var k = n + 1; var s = ""; while (k > 0) { s = ('A' + (k - 1) % 26) + s; k = (k - 1) / 26 }; return s }
    private fun colIdx(s: String): Int = s.uppercase().fold(0) { a, c -> a * 26 + (c - 'A' + 1) } - 1

    /** Valor de la celda (r,c): Double, String, Boolean o "#ERR". */
    private val TOKEN = Regex("(\"[^\"]*\")|(?<![A-Za-z0-9_])(\\$?)([A-Za-z]{1,3})(\\$?)(\\d+)(?![A-Za-z0-9_(])")
    /** Reescribe las referencias A1 de una fórmula. `map(fila, col, filaAbsoluta, colAbsoluta)` da la nueva posición, o null si la celda desaparece (queda #REF!). */
    fun rewrite(f: String, map: (Int, Int, Boolean, Boolean) -> Pair<Int, Int>?): String = TOKEN.replace(f) { m ->
        if (m.groups[1] != null) m.value else {
            val n = map(m.groupValues[5].toInt() - 1, colIdx(m.groupValues[3]), m.groupValues[2] == "$", m.groupValues[4] == "$")
            if (n == null || n.first < 0 || n.second < 0) "#REF!" else m.groupValues[2] + colName(n.second) + m.groupValues[4] + (n.first + 1)
        }
    }
    private val REF = Regex("^([A-Za-z]{1,3})(\\d+)$")

    /** `get(r, c)` devuelve el texto de la celda; `cache` guarda los valores ya calculados (se calcula solo lo que se pide, como hace Excel con lo que se ve). */
    fun value(get: (Int, Int) -> String, r: Int, c: Int, cache: HashMap<Int, Any>, depth: Int = 0): Any {
        if (r < 0 || c < 0 || r >= 5000 || c >= 1000) return ""
        val key = r * 1000 + c
        cache[key]?.let { return it }
        val raw = get(r, c)
        val v: Any = if (raw.length > 1 && raw[0] == '=') {
            if (depth > 50) "#CICLO" else try { Parser(raw.substring(1)) { rr, cc -> value(get, rr, cc, cache, depth + 1) }.parse() } catch (e: Exception) { "#ERR" }
        } else raw.trim().takeIf { it.isNotEmpty() }?.toDoubleOrNull() ?: raw
        cache[key] = v; return v
    }
    fun show(v: Any): String = when (v) {
        is Double -> if (v.isNaN() || v.isInfinite()) "#NUM" else if (v == Math.rint(v) && Math.abs(v) < 1e15) v.toLong().toString() else ((Math.round(v * 1e10) / 1e10).toString())
        is Boolean -> if (v) "VERDADERO" else "FALSO"
        else -> v.toString()
    }

    private class Parser(val s: String, val cell: (Int, Int) -> Any) {
        var i = 0
        fun ws() { while (i < s.length && s[i] == ' ') i++ }
        fun peek(): Char = if (i < s.length) s[i] else '\u0000'
        fun parse(): Any { val v = cmp(); ws(); if (i < s.length) throw IllegalStateException("x"); return first(v) }
        fun first(v: Any): Any = if (v is List<*>) (v.firstOrNull() ?: "") else v
        fun flat(v: Any): List<Any> = if (v is List<*>) v.flatMap { flat(it!!) } else listOf(v)
        fun num(x: Any): Double { val v = first(x); return when (v) { is Double -> v; is Boolean -> if (v) 1.0 else 0.0; is String -> if (v.isBlank()) 0.0 else v.toDoubleOrNull() ?: throw IllegalStateException("v"); else -> 0.0 } }
        fun nums(a: List<Any>) = a.flatMap { flat(it) }.filterIsInstance<Double>()
        fun truthy(x: Any): Boolean { val v = first(x); return when (v) { is Boolean -> v; is Double -> v != 0.0; is String -> v.isNotEmpty(); else -> false } }

        fun cmp(): Any {
            var l = cat()
            while (true) {
                ws()
                val op = when { s.startsWith("<>", i) -> "<>"; s.startsWith("<=", i) -> "<="; s.startsWith(">=", i) -> ">="; peek() == '=' -> "="; peek() == '<' -> "<"; peek() == '>' -> ">"; else -> null } ?: break
                i += op.length; val r = cat()
                val a = first(l); val b = first(r)
                val x = (a as? Double) ?: (a as? String)?.toDoubleOrNull(); val y = (b as? Double) ?: (b as? String)?.toDoubleOrNull()
                val c = if (x != null && y != null) x.compareTo(y) else a.toString().compareTo(b.toString())
                l = when (op) { "=" -> c == 0; "<>" -> c != 0; "<" -> c < 0; ">" -> c > 0; "<=" -> c <= 0; else -> c >= 0 }
            }
            return l
        }
        fun cat(): Any { var l = add(); while (true) { ws(); if (peek() != '&') break; i++; l = show(first(l)) + show(first(add())) }; return l }
        fun add(): Any { var l = mul(); while (true) { ws(); val c = peek(); if (c != '+' && c != '-') break; i++; val r = mul(); l = if (c == '+') num(l) + num(r) else num(l) - num(r) }; return l }
        fun mul(): Any { var l = pw(); while (true) { ws(); val c = peek(); if (c != '*' && c != '/') break; i++; val r = pw(); if (c == '*') l = num(l) * num(r) else { if (num(r) == 0.0) return "#DIV/0"; l = num(l) / num(r) } }; return l }
        fun pw(): Any { var l = un(); while (true) { ws(); if (peek() != '^') break; i++; l = Math.pow(num(l), num(un())) }; return l }
        fun un(): Any { ws(); if (peek() == '-') { i++; return -num(un()) }; if (peek() == '+') { i++; return un() }; var v = prim(); ws(); while (peek() == '%') { i++; v = num(v) / 100; ws() }; return v }
        fun prim(): Any {
            ws(); val c = peek()
            if (c == '(') { i++; val v = cmp(); ws(); if (peek() != ')') throw IllegalStateException("x"); i++; return v }
            if (c == '"') { i++; val sb = StringBuilder(); while (true) { if (i >= s.length) throw IllegalStateException("x"); if (s[i] == '"') { if (i + 1 < s.length && s[i + 1] == '"') { sb.append('"'); i += 2; continue }; i++; break }; sb.append(s[i++]) }; return sb.toString() }
            if (c.isDigit() || c == '.') { val st = i; while (i < s.length && (s[i].isDigit() || s[i] == '.')) i++; return s.substring(st, i).toDouble() }
            if (c.isLetter() || c == '$') {
                val st = i; while (i < s.length && (s[i].isLetterOrDigit() || s[i] == '$' || s[i] == '.')) i++
                val id = s.substring(st, i).replace("$", "")
                if (peek() == '(') {
                    i++; val args = ArrayList<Any>(); ws()
                    if (peek() != ')') while (true) { args.add(cmp()); ws(); if (peek() == ',' || peek() == ';') { i++; continue }; break }
                    if (peek() != ')') throw IllegalStateException("x"); i++; return fn(id.uppercase(), args)
                }
                if (id.equals("TRUE", true)) return true; if (id.equals("FALSE", true)) return false
                val m = REF.find(id) ?: throw IllegalStateException("x")
                val r1 = m.groupValues[2].toInt() - 1; val c1 = colIdx(m.groupValues[1])
                if (peek() == ':') {
                    i++; val st2 = i; while (i < s.length && (s[i].isLetterOrDigit() || s[i] == '$')) i++
                    val m2 = REF.find(s.substring(st2, i).replace("$", "")) ?: throw IllegalStateException("x")
                    val r2 = m2.groupValues[2].toInt() - 1; val c2 = colIdx(m2.groupValues[1]); val out = ArrayList<Any>()
                    for (r in minOf(r1, r2)..minOf(maxOf(r1, r2), 1999)) for (cc in minOf(c1, c2)..minOf(maxOf(c1, c2), 199)) out.add(cell(r, cc))
                    return out
                }
                return cell(r1, c1)
            }
            throw IllegalStateException("x")
        }
        fun fn(n: String, a: List<Any>): Any = when (n) {
            "SUM" -> nums(a).sum(); "AVERAGE" -> nums(a).let { if (it.isEmpty()) "#DIV/0" else it.sum() / it.size }
            "MIN" -> nums(a).minOrNull() ?: 0.0; "MAX" -> nums(a).maxOrNull() ?: 0.0; "COUNT" -> nums(a).size.toDouble()
            "COUNTA" -> a.flatMap { flat(it) }.count { it != "" }.toDouble(); "PRODUCT" -> nums(a).fold(1.0) { x, y -> x * y }
            "ABS" -> Math.abs(num(a[0])); "SQRT" -> Math.sqrt(num(a[0])); "INT" -> Math.floor(num(a[0])); "MOD" -> num(a[0]) % num(a[1]); "POWER" -> Math.pow(num(a[0]), num(a[1]))
            "ROUND" -> { val d = Math.pow(10.0, if (a.size > 1) num(a[1]) else 0.0); Math.round(num(a[0]) * d) / d }
            "IF" -> if (truthy(a[0])) first(a[1]) else (a.getOrNull(2)?.let { first(it) } ?: false)
            "AND" -> a.flatMap { flat(it) }.all { truthy(it) }; "OR" -> a.flatMap { flat(it) }.any { truthy(it) }; "NOT" -> !truthy(a[0])
            "CONCAT" -> a.flatMap { flat(it) }.joinToString("") { show(it) }; "LEN" -> show(first(a[0])).length.toDouble()
            "UPPER" -> show(first(a[0])).uppercase(); "LOWER" -> show(first(a[0])).lowercase(); "PI" -> Math.PI
            else -> throw IllegalStateException("f")
        }
    }
}
