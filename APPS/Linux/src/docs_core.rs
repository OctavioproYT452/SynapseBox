//! Núcleo de los documentos (sin dependencias, idéntico en Windows y Linux): fórmulas de la hoja de cálculo y
//! conversión entre el texto con marcas del editor y el HTML que guarda el servidor.
//!
//! Marcas del texto: `# `, `## `, `### ` títulos · `- ` viñeta · `1. ` lista numerada · `> ` cita · `[c] `, `[r] `, `[j] ` alineación ·
//! `**negrita**` · `*cursiva*` · `__subrayado__` · `~~tachado~~`.

// ===================== Hoja de cálculo =====================
pub fn col_name(n: usize) -> String {
    let mut k = n + 1; let mut s = String::new();
    while k > 0 { s.insert(0, (b'A' + ((k - 1) % 26) as u8) as char); k = (k - 1) / 26; }
    s
}
fn col_idx(s: &str) -> usize { s.to_uppercase().bytes().fold(0usize, |a, c| a * 26 + (c - b'A' + 1) as usize) - 1 }

#[derive(Clone, Debug, PartialEq)]
pub enum Val { Num(f64), Str(String), Bool(bool) }
impl Val {
    pub fn show(&self) -> String {
        match self {
            Val::Num(n) => { if n.is_nan() || n.is_infinite() { "#NUM".into() } else if *n == n.round() && n.abs() < 1e15 { format!("{}", *n as i64) } else { let r = (n * 1e10).round() / 1e10; format!("{}", r) } }
            Val::Bool(b) => if *b { "VERDADERO".into() } else { "FALSO".into() },
            Val::Str(s) => s.clone(),
        }
    }
    pub fn is_num(&self) -> bool { matches!(self, Val::Num(_)) }
}

pub type Cache = std::collections::HashMap<(usize, usize), Val>;

/// Valor de la celda (r, c). Los errores se devuelven como texto `#ERR`, `#CICLO`, etc.
pub fn value(rows: &[Vec<String>], r: usize, c: usize, cache: &mut Cache, depth: u32) -> Val {
    if let Some(v) = cache.get(&(r, c)) { return v.clone(); }
    let raw = rows.get(r).and_then(|x| x.get(c)).cloned().unwrap_or_default();
    let v = if raw.len() > 1 && raw.starts_with('=') {
        if depth > 50 { Val::Str("#CICLO".into()) } else {
            let mut p = Parser { s: raw[1..].chars().collect(), i: 0, rows, cache, depth };
            match p.parse() { Ok(v) => v, Err(_) => Val::Str("#ERR".into()) }
        }
    } else { match raw.trim().parse::<f64>() { Ok(n) if !raw.trim().is_empty() => Val::Num(n), _ => Val::Str(raw) } };
    cache.insert((r, c), v.clone()); v
}

struct Parser<'a> { s: Vec<char>, i: usize, rows: &'a [Vec<String>], cache: &'a mut Cache, depth: u32 }
type PR<T> = Result<T, ()>;
enum Arg { One(Val), Many(Vec<Val>) }

impl<'a> Parser<'a> {
    fn ws(&mut self) { while self.i < self.s.len() && self.s[self.i] == ' ' { self.i += 1; } }
    fn peek(&self) -> char { *self.s.get(self.i).unwrap_or(&'\0') }
    fn starts(&self, t: &str) -> bool { t.chars().enumerate().all(|(k, c)| self.s.get(self.i + k) == Some(&c)) }
    fn parse(&mut self) -> PR<Val> { let v = self.cmp()?; self.ws(); if self.i < self.s.len() { return Err(()) } Ok(Self::first(v)) }
    fn first(a: Arg) -> Val { match a { Arg::One(v) => v, Arg::Many(m) => m.into_iter().next().unwrap_or(Val::Str(String::new())) } }
    fn flat(a: &[Arg]) -> Vec<Val> { let mut o = vec![]; for x in a { match x { Arg::One(v) => o.push(v.clone()), Arg::Many(m) => o.extend(m.iter().cloned()) } } o }
    fn nums(a: &[Arg]) -> Vec<f64> { Self::flat(a).into_iter().filter_map(|v| if let Val::Num(n) = v { Some(n) } else { None }).collect() }
    fn num(a: &Arg) -> PR<f64> { match Self::first_ref(a) { Val::Num(n) => Ok(n), Val::Bool(b) => Ok(if b { 1.0 } else { 0.0 }), Val::Str(s) => if s.trim().is_empty() { Ok(0.0) } else { s.trim().parse().map_err(|_| ()) } } }
    fn first_ref(a: &Arg) -> Val { match a { Arg::One(v) => v.clone(), Arg::Many(m) => m.first().cloned().unwrap_or(Val::Str(String::new())) } }
    fn truthy(a: &Arg) -> bool { match Self::first_ref(a) { Val::Bool(b) => b, Val::Num(n) => n != 0.0, Val::Str(s) => !s.is_empty() } }

    fn cmp(&mut self) -> PR<Arg> {
        let mut l = self.cat()?;
        loop {
            self.ws();
            let op = if self.starts("<>") { "<>" } else if self.starts("<=") { "<=" } else if self.starts(">=") { ">=" } else if self.peek() == '=' { "=" } else if self.peek() == '<' { "<" } else if self.peek() == '>' { ">" } else { break };
            self.i += op.len(); let r = self.cat()?;
            let (a, b) = (Self::first_ref(&l), Self::first_ref(&r));
            let as_n = |v: &Val| match v { Val::Num(n) => Some(*n), Val::Str(s) => s.trim().parse::<f64>().ok(), _ => None };
            let o = match (as_n(&a), as_n(&b)) { (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal), _ => a.show().cmp(&b.show()) };
            use std::cmp::Ordering::*;
            l = Arg::One(Val::Bool(match op { "=" => o == Equal, "<>" => o != Equal, "<" => o == Less, ">" => o == Greater, "<=" => o != Greater, _ => o != Less }));
        }
        Ok(l)
    }
    fn cat(&mut self) -> PR<Arg> {
        let mut l = self.add()?;
        loop { self.ws(); if self.peek() != '&' { break } self.i += 1; let r = self.add()?; l = Arg::One(Val::Str(format!("{}{}", Self::first_ref(&l).show(), Self::first_ref(&r).show()))); }
        Ok(l)
    }
    fn add(&mut self) -> PR<Arg> {
        let mut l = self.mul()?;
        loop { self.ws(); let c = self.peek(); if c != '+' && c != '-' { break } self.i += 1; let r = self.mul()?; let (x, y) = (Self::num(&l)?, Self::num(&r)?); l = Arg::One(Val::Num(if c == '+' { x + y } else { x - y })); }
        Ok(l)
    }
    fn mul(&mut self) -> PR<Arg> {
        let mut l = self.pw()?;
        loop {
            self.ws(); let c = self.peek(); if c != '*' && c != '/' { break } self.i += 1; let r = self.pw()?; let (x, y) = (Self::num(&l)?, Self::num(&r)?);
            if c == '/' && y == 0.0 { return Ok(Arg::One(Val::Str("#DIV/0".into()))) }
            l = Arg::One(Val::Num(if c == '*' { x * y } else { x / y }));
        }
        Ok(l)
    }
    fn pw(&mut self) -> PR<Arg> {
        let mut l = self.un()?;
        loop { self.ws(); if self.peek() != '^' { break } self.i += 1; let r = self.un()?; l = Arg::One(Val::Num(Self::num(&l)?.powf(Self::num(&r)?))); }
        Ok(l)
    }
    fn un(&mut self) -> PR<Arg> {
        self.ws();
        if self.peek() == '-' { self.i += 1; let v = self.un()?; return Ok(Arg::One(Val::Num(-Self::num(&v)?))) }
        if self.peek() == '+' { self.i += 1; return self.un() }
        let mut v = self.prim()?; self.ws();
        while self.peek() == '%' { self.i += 1; v = Arg::One(Val::Num(Self::num(&v)? / 100.0)); self.ws(); }
        Ok(v)
    }
    fn prim(&mut self) -> PR<Arg> {
        self.ws(); let c = self.peek();
        if c == '(' { self.i += 1; let v = self.cmp()?; self.ws(); if self.peek() != ')' { return Err(()) } self.i += 1; return Ok(v) }
        if c == '"' {
            self.i += 1; let mut o = String::new();
            loop { if self.i >= self.s.len() { return Err(()) } if self.s[self.i] == '"' { if self.s.get(self.i + 1) == Some(&'"') { o.push('"'); self.i += 2; continue } self.i += 1; break } o.push(self.s[self.i]); self.i += 1; }
            return Ok(Arg::One(Val::Str(o)))
        }
        if c.is_ascii_digit() || c == '.' { let st = self.i; while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == '.') { self.i += 1; } return self.s[st..self.i].iter().collect::<String>().parse().map(|n| Arg::One(Val::Num(n))).map_err(|_| ()) }
        if c.is_alphabetic() || c == '$' {
            let st = self.i; while self.i < self.s.len() && (self.s[self.i].is_alphanumeric() || self.s[self.i] == '$' || self.s[self.i] == '.') { self.i += 1; }
            let id: String = self.s[st..self.i].iter().filter(|c| **c != '$').collect();
            if self.peek() == '(' {
                self.i += 1; let mut args = vec![]; self.ws();
                if self.peek() != ')' { loop { args.push(self.cmp()?); self.ws(); if self.peek() == ',' || self.peek() == ';' { self.i += 1; continue } break } }
                if self.peek() != ')' { return Err(()) } self.i += 1; return self.func(&id.to_uppercase(), &args)
            }
            if id.eq_ignore_ascii_case("TRUE") { return Ok(Arg::One(Val::Bool(true))) }
            if id.eq_ignore_ascii_case("FALSE") { return Ok(Arg::One(Val::Bool(false))) }
            let (r1, c1) = Self::cellref(&id)?;
            if self.peek() == ':' {
                self.i += 1; let st2 = self.i; while self.i < self.s.len() && (self.s[self.i].is_alphanumeric() || self.s[self.i] == '$') { self.i += 1; }
                let id2: String = self.s[st2..self.i].iter().filter(|c| **c != '$').collect(); let (r2, c2) = Self::cellref(&id2)?;
                let mut o = vec![];
                for r in r1.min(r2)..=r1.max(r2).min(1999) { for cc in c1.min(c2)..=c1.max(c2).min(199) { o.push(self.cell(r, cc)); } }
                return Ok(Arg::Many(o))
            }
            return Ok(Arg::One(self.cell(r1, c1)))
        }
        Err(())
    }
    fn cell(&mut self, r: usize, c: usize) -> Val { value(self.rows, r, c, self.cache, self.depth + 1) }
    fn cellref(id: &str) -> PR<(usize, usize)> {
        let letters: String = id.chars().take_while(|c| c.is_ascii_alphabetic()).collect(); let digits: String = id.chars().skip(letters.len()).collect();
        if letters.is_empty() || letters.len() > 3 || digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) { return Err(()) }
        let n: usize = digits.parse().map_err(|_| ())?; if n == 0 { return Err(()) }
        Ok((n - 1, col_idx(&letters)))
    }
    fn func(&mut self, n: &str, a: &[Arg]) -> PR<Arg> {
        let one = |v: Val| Ok(Arg::One(v)); let num = |x: f64| Ok(Arg::One(Val::Num(x)));
        let a0 = || a.get(0).ok_or(());
        match n {
            "SUM" => num(Self::nums(a).iter().sum()),
            "AVERAGE" => { let v = Self::nums(a); if v.is_empty() { one(Val::Str("#DIV/0".into())) } else { num(v.iter().sum::<f64>() / v.len() as f64) } }
            "MIN" => { let v = Self::nums(a); num(if v.is_empty() { 0.0 } else { v.into_iter().fold(f64::INFINITY, f64::min) }) }
            "MAX" => { let v = Self::nums(a); num(if v.is_empty() { 0.0 } else { v.into_iter().fold(f64::NEG_INFINITY, f64::max) }) }
            "COUNT" => num(Self::nums(a).len() as f64),
            "COUNTA" => num(Self::flat(a).iter().filter(|v| v.show() != "").count() as f64),
            "PRODUCT" => num(Self::nums(a).iter().product()),
            "ABS" => num(Self::num(a0()?)?.abs()), "SQRT" => num(Self::num(a0()?)?.sqrt()), "INT" => num(Self::num(a0()?)?.floor()),
            "MOD" => num(Self::num(a0()?)? % Self::num(a.get(1).ok_or(())?)?), "POWER" => num(Self::num(a0()?)?.powf(Self::num(a.get(1).ok_or(())?)?)),
            "ROUND" => { let d = 10f64.powf(if a.len() > 1 { Self::num(&a[1])? } else { 0.0 }); num((Self::num(a0()?)? * d).round() / d) }
            "IF" => { if Self::truthy(a0()?) { one(Self::first_ref(a.get(1).ok_or(())?)) } else { one(a.get(2).map(Self::first_ref).unwrap_or(Val::Bool(false))) } }
            "AND" => one(Val::Bool(Self::flat(a).iter().all(|v| Self::truthy(&Arg::One(v.clone()))))),
            "OR" => one(Val::Bool(Self::flat(a).iter().any(|v| Self::truthy(&Arg::One(v.clone()))))),
            "NOT" => one(Val::Bool(!Self::truthy(a0()?))),
            "CONCAT" => one(Val::Str(Self::flat(a).iter().map(|v| v.show()).collect())),
            "LEN" => num(Self::first_ref(a0()?).show().chars().count() as f64),
            "UPPER" => one(Val::Str(Self::first_ref(a0()?).show().to_uppercase())), "LOWER" => one(Val::Str(Self::first_ref(a0()?).show().to_lowercase())),
            "PI" => num(std::f64::consts::PI),
            _ => Err(()),
        }
    }
}

// ===================== Texto con marcas ⇄ HTML =====================

/// Convierte el texto con marcas en el HTML que se guarda en el servidor.
pub fn markup_to_html(t: &str) -> String {
    let mut out = String::new(); let mut list: Option<&'static str> = None;
    for line in t.split('\n') {
        let mut l = line; let mut al = ""; let mut tag = "p"; let mut item = false; let mut ord = false;
        for (m, a) in [("[c] ", "center"), ("[r] ", "right"), ("[j] ", "justify")] { if let Some(r) = l.strip_prefix(m) { l = r; al = a; } }
        if let Some(r) = l.strip_prefix("### ") { l = r; tag = "h3"; } else if let Some(r) = l.strip_prefix("## ") { l = r; tag = "h2"; } else if let Some(r) = l.strip_prefix("# ") { l = r; tag = "h1"; }
        else if let Some(r) = l.strip_prefix("> ") { l = r; tag = "blockquote"; }
        else if let Some(r) = l.strip_prefix("- ") { l = r; item = true; }
        else { let d = l.chars().take_while(|c| c.is_ascii_digit()).count(); if d > 0 && l[d..].starts_with(". ") { l = &l[d + 2..]; item = true; ord = true; } }
        let want = if item { Some(if ord { "ol" } else { "ul" }) } else { None };
        if list != want { if let Some(o) = list { out.push_str(&format!("</{}>", o)); } if let Some(w) = want { out.push_str(&format!("<{}>", w)); } list = want; }
        let inner = inline(l);
        let st = if al.is_empty() { String::new() } else { format!(" style=\"text-align:{}\"", al) };
        if item { out.push_str(&format!("<li{}>{}</li>", st, inner)); }
        else if l.is_empty() { out.push_str("<p><br></p>"); }
        else { out.push_str(&format!("<{0}{1}>{2}</{0}>", tag, st, inner)); }
    }
    if let Some(o) = list { out.push_str(&format!("</{}>", o)); }
    out
}
fn inline(l: &str) -> String {
    let c: Vec<char> = l.chars().collect(); let mut o = String::new(); let (mut b, mut i, mut u, mut s) = (false, false, false, false); let mut k = 0;
    let at = |k: usize, m: &str| m.chars().enumerate().all(|(j, ch)| c.get(k + j) == Some(&ch));
    while k < c.len() {
        if at(k, "**") { o.push_str(if b { "</b>" } else { "<b>" }); b = !b; k += 2; }
        else if at(k, "__") { o.push_str(if u { "</u>" } else { "<u>" }); u = !u; k += 2; }
        else if at(k, "~~") { o.push_str(if s { "</s>" } else { "<s>" }); s = !s; k += 2; }
        else if c[k] == '*' { o.push_str(if i { "</i>" } else { "<i>" }); i = !i; k += 1; }
        else { match c[k] { '&' => o.push_str("&amp;"), '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"), x => o.push(x) } k += 1; }
    }
    if s { o.push_str("</s>"); } if u { o.push_str("</u>"); } if i { o.push_str("</i>"); } if b { o.push_str("</b>"); }
    o
}

/// ¿Tiene el HTML elementos que el editor de texto con marcas no puede conservar (tablas e imágenes)?
pub fn html_has_complex(h: &str) -> bool { let l = h.to_lowercase(); l.contains("<table") || l.contains("<img") }

fn unescape(s: &str) -> String { s.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&") }
fn attr<'a>(tag: &'a str, name: &str) -> String {
    let l = tag.to_lowercase();
    if let Some(p) = l.find(&format!("{}=", name)) {
        let rest = &tag[p + name.len() + 1..];
        if let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') { return rest[1..].split(q).next().unwrap_or("").to_string() }
    }
    String::new()
}

/// Convierte el HTML del servidor en texto con marcas (conserva títulos, listas, citas, alineación y negrita/cursiva/subrayado/tachado).
pub fn html_to_markup(h: &str) -> String {
    let mut out = String::new(); let mut stack: Vec<(String, Vec<&'static str>)> = vec![]; let mut list: Vec<(bool, usize)> = vec![];
    let mut pending = String::new(); // prefijo de bloque ya emitido en la línea actual
    let ch: Vec<char> = h.chars().collect(); let mut i = 0; let mut text = String::new();
    let nl = |out: &mut String| { if !out.is_empty() && !out.ends_with('\n') { out.push('\n'); } };
    let flush = |text: &mut String, out: &mut String| { if !text.is_empty() { out.push_str(&unescape(&text.replace(['\n', '\r'], " "))); text.clear(); } };
    while i < ch.len() {
        if ch[i] == '<' {
            let end = match ch[i..].iter().position(|c| *c == '>') { Some(e) => i + e, None => break };
            let tag: String = ch[i + 1..end].iter().collect(); i = end + 1;
            let closing = tag.starts_with('/'); let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_lowercase();
            flush(&mut text, &mut out);
            match (closing, name.as_str()) {
                (false, "br") => { out.push('\n'); }
                (false, "p") | (false, "h1") | (false, "h2") | (false, "h3") | (false, "blockquote") | (false, "div") => {
                    nl(&mut out);
                    let al = attr(&tag, "style").to_lowercase(); let mut pre = String::new();
                    if al.contains("text-align:center") || al.contains("text-align: center") { pre.push_str("[c] "); } else if al.contains("text-align:right") || al.contains("text-align: right") { pre.push_str("[r] "); } else if al.contains("justify") { pre.push_str("[j] "); }
                    pre.push_str(match name.as_str() { "h1" => "# ", "h2" => "## ", "h3" => "### ", "blockquote" => "> ", _ => "" });
                    out.push_str(&pre); pending = pre;
                }
                (true, "p") | (true, "h1") | (true, "h2") | (true, "h3") | (true, "blockquote") | (true, "div") => { nl(&mut out); pending.clear(); }
                (false, "ul") => list.push((false, 0)), (false, "ol") => list.push((true, 0)), (true, "ul") | (true, "ol") => { list.pop(); }
                (false, "li") => { nl(&mut out); if let Some(l) = list.last_mut() { l.1 += 1; if l.0 { out.push_str(&format!("{}. ", l.1)); } else { out.push_str("- "); } } else { out.push_str("- "); } }
                (true, "li") => nl(&mut out),
                (false, n) if matches!(n, "b" | "strong" | "i" | "em" | "u" | "s" | "strike" | "del" | "span" | "font") => {
                    let mut m: Vec<&'static str> = match n { "b" | "strong" => vec!["**"], "i" | "em" => vec!["*"], "u" => vec!["__"], "s" | "strike" | "del" => vec!["~~"], _ => vec![] };
                    let st = attr(&tag, "style").to_lowercase().replace(' ', "");
                    if st.contains("font-weight:bold") || st.contains("font-weight:700") { m.push("**"); } if st.contains("font-style:italic") { m.push("*"); }
                    if st.contains("underline") { m.push("__"); } if st.contains("line-through") { m.push("~~"); }
                    for x in &m { out.push_str(x); } stack.push((n.to_string(), m));
                }
                (true, n) if matches!(n, "b" | "strong" | "i" | "em" | "u" | "s" | "strike" | "del" | "span" | "font") => {
                    if let Some(p) = stack.iter().rposition(|(t, _)| t == n) { let (_, m) = stack.remove(p); for x in m.iter().rev() { out.push_str(x); } }
                }
                _ => {}
            }
        } else { text.push(ch[i]); i += 1; }
    }
    flush(&mut text, &mut out); let _ = pending;
    while out.ends_with('\n') { out.pop(); }
    out
}


// ---- 1.8 / 1.7: reajuste de referencias, rellenar, serie y búsqueda (sin dependencias) ----
/// Reescribe las referencias A1 de una fórmula (salta el texto entre comillas). `map(fila, col, fila_abs, col_abs)` devuelve la nueva posición o `None` (queda `#REF!`).
pub fn rewrite_refs(f: &str, map: &dyn Fn(usize, usize, bool, bool) -> Option<(usize, usize)>) -> String {
    let ch: Vec<char> = f.chars().collect(); let mut out = String::new(); let mut i = 0;
    while i < ch.len() {
        let c = ch[i];
        if c == '"' { out.push(c); i += 1; while i < ch.len() { out.push(ch[i]); i += 1; if ch[i - 1] == '"' { break; } } continue; }
        let prev_word = i > 0 && (ch[i - 1].is_ascii_alphanumeric() || ch[i - 1] == '_');
        if !prev_word && (c == '$' || c.is_ascii_alphabetic()) {
            let mut j = i; let ac = ch[j] == '$'; if ac { j += 1; }
            let ls = j; while j < ch.len() && ch[j].is_ascii_alphabetic() { j += 1; }
            let letters = j - ls;
            if (1..=3).contains(&letters) {
                let cs: String = ch[ls..j].iter().collect();
                let ar = j < ch.len() && ch[j] == '$'; let mut k = if ar { j + 1 } else { j };
                let ds = k; while k < ch.len() && ch[k].is_ascii_digit() { k += 1; }
                let end_ok = k >= ch.len() || !(ch[k].is_ascii_alphanumeric() || ch[k] == '_' || ch[k] == '(');
                if k > ds && end_ok {
                    let row: usize = ch[ds..k].iter().collect::<String>().parse().unwrap_or(0);
                    if row >= 1 {
                        match map(row - 1, col_idx(&cs), ar, ac) {
                            Some((nr, nc)) => { if ac { out.push('$'); } out.push_str(&col_name(nc)); if ar { out.push('$'); } out.push_str(&(nr + 1).to_string()); }
                            None => out.push_str("#REF!"),
                        }
                        i = k; continue;
                    }
                }
            }
        }
        out.push(c); i += 1;
    }
    out
}
/// Aplica `rewrite_refs` a todas las fórmulas de la hoja (al insertar o borrar filas/columnas).
pub fn fix_rows(rows: &mut [Vec<String>], map: &dyn Fn(usize, usize) -> Option<(usize, usize)>) {
    for r in rows.iter_mut() { for v in r.iter_mut() { if v.len() > 1 && v.starts_with('=') { *v = rewrite_refs(v, &|r, c, _, _| map(r, c)); } } }
}
fn shifted(f: &str, dr: isize, dc: isize) -> String {
    rewrite_refs(f, &|r, c, ar, ac| { let nr = if ar { r as isize } else { r as isize + dr }; let nc = if ac { c as isize } else { c as isize + dc }; if nr < 0 || nc < 0 { None } else { Some((nr as usize, nc as usize)) } })
}
/// Rellenar: copia la primera fila (abajo) o columna (derecha) del rango; las fórmulas ajustan sus referencias relativas.
pub fn fill(rows: &mut [Vec<String>], r0: usize, c0: usize, r1: usize, c1: usize, down: bool) {
    let get = |rows: &[Vec<String>], r: usize, c: usize| rows.get(r).and_then(|x| x.get(c)).cloned().unwrap_or_default();
    let put = |rows: &mut [Vec<String>], r: usize, c: usize, v: String| { if let Some(x) = rows.get_mut(r).and_then(|x| x.get_mut(c)) { *x = v; } };
    if down { for c in c0..=c1 { let s = get(rows, r0, c); for r in r0 + 1..=r1 { let v = if s.starts_with('=') { shifted(&s, (r - r0) as isize, 0) } else { s.clone() }; put(rows, r, c, v); } } }
    else { for r in r0..=r1 { let s = get(rows, r, c0); for c in c0 + 1..=c1 { let v = if s.starts_with('=') { shifted(&s, 0, (c - c0) as isize) } else { s.clone() }; put(rows, r, c, v); } } }
}
/// Serie numérica hacia abajo con el paso de las dos primeras celdas (1 si solo hay una). Si no son números, copia.
pub fn series(rows: &mut [Vec<String>], r0: usize, c0: usize, r1: usize, c1: usize) {
    for c in c0..=c1 {
        let mut cache = Cache::new();
        let a = match value(rows, r0, c, &mut cache, 0) { Val::Num(n) if !rows[r0][c].starts_with('=') => n, _ => { fill(rows, r0, c, r1, c, true); continue } };
        let b = if r1 > r0 + 1 { if let Val::Num(n) = value(rows, r0 + 1, c, &mut cache, 0) { Some(n) } else { None } } else { None };
        let step = b.map(|b| b - a).unwrap_or(1.0); let from = if b.is_some() { r0 + 2 } else { r0 + 1 };
        for r in from..=r1 { rows[r][c] = Val::Num(a + step * (r - r0) as f64).show(); }
    }
}
/// Siguiente celda (orden de filas) cuyo texto o valor contiene `q`, después de `from`; da la vuelta al final.
pub fn find(rows: &[Vec<String>], q: &str, from: (usize, usize)) -> Option<(usize, usize)> {
    if q.is_empty() { return None; }
    let ql = q.to_lowercase(); let mut cache = Cache::new(); let mut all = Vec::new();
    for (r, row) in rows.iter().enumerate() { for (c, raw) in row.iter().enumerate() { if raw.is_empty() { continue; }
        if raw.to_lowercase().contains(&ql) || value(rows, r, c, &mut cache, 0).show().to_lowercase().contains(&ql) { all.push((r, c)); } } }
    all.iter().find(|&&p| p > from).or(all.first()).copied()
}
/// Reemplaza `q` por `with` (sin distinguir mayúsculas) en el texto de todas las celdas; devuelve cuántas cambió.
pub fn replace_all(rows: &mut [Vec<String>], q: &str, with: &str) -> usize {
    if q.is_empty() { return 0 } let ql = q.to_lowercase(); let mut n = 0;
    for row in rows.iter_mut() { for v in row.iter_mut() { let l = v.to_lowercase();
        if l.len() == v.len() && l.contains(&ql) { let mut o = String::new(); let mut i = 0; while let Some(p) = l[i..].find(&ql) { o.push_str(&v[i..i + p]); o.push_str(with); i += p + ql.len(); } o.push_str(&v[i..]); *v = o; n += 1; } } }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rows(v: &[&[&str]]) -> Vec<Vec<String>> { v.iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect() }
    fn ev(r: &[Vec<String>], row: usize, col: usize) -> String { value(r, row, col, &mut Cache::new(), 0).show() }
    #[test] fn formulas() {
        let r = rows(&[&["1", "2", "=A1+B1*2"], &["=SUM(A1:C1)", "=IF(A1<B1,\"si\",\"no\")", "=A1/0"], &["=ROUND(3.14159,2)", "=C3", "=SQRT(16)^2&\"x\""], &["=(1+2)*3-4%", "=foo(1)", "=MAX(A1:B2)"], &["=MIN(A1:B1)", "=AVERAGE(A1:B1)", "=COUNT(A1:C1)"]]);
        let got: Vec<String> = (0..5).flat_map(|i| (0..3).map(move |j| (i, j))).map(|(i, j)| ev(&r, i, j)).collect();
        assert_eq!(got, ["1", "2", "5", "8", "si", "#DIV/0", "3.14", "16x", "16x", "8.96", "#ERR", "8", "1", "1.5", "3"]);
    }
    #[test] fn cycle() { let r = rows(&[&["=A1"]]); assert_eq!(ev(&r, 0, 0), "#CICLO"); }
    #[test] fn names() { assert_eq!(col_name(0), "A"); assert_eq!(col_name(25), "Z"); assert_eq!(col_name(26), "AA"); }
    #[test] fn to_html() {
        let h = markup_to_html("# Título\nHola **mundo** y *tú*\n\n- uno\n- dos\n1. a\n[c] centrado\n> cita & <x>");
        assert_eq!(h, "<h1>Título</h1><p>Hola <b>mundo</b> y <i>tú</i></p><p><br></p><ul><li>uno</li><li>dos</li></ul><ol><li>a</li></ol><p style=\"text-align:center\">centrado</p><blockquote>cita &amp; &lt;x&gt;</blockquote>");
    }
    #[test] fn roundtrip() {
        let m = "# Título\nHola **mundo** y *tú* __sub__ ~~tach~~\n- uno\n- dos\n1. a\n2. b\n[c] centrado\n> cita";
        assert_eq!(html_to_markup(&markup_to_html(m)), m);
    }
    #[test] fn from_web() {
        let h = "<h2 style=\"x\">Hola</h2><p>Texto <span style=\"font-weight: bold; font-size: 14pt\">fuerte</span> &amp; fin<br>otra</p><p style=\"text-align: right\">der</p>";
        assert_eq!(html_to_markup(h), "## Hola\nTexto **fuerte** & fin\notra\n[r] der");
        assert!(html_has_complex("<table><tr>")); assert!(!html_has_complex("<p>x</p>"));
    }

    #[test]
    fn refs_fill_find() {
        let mut m = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let _ = &mut m;
        assert_eq!(rewrite_refs("=SUM(A1:A2)+$A$1+LOG10(B2)&\"A1\"", &|r, c, ar, ac| Some((if ar { r } else { r + 1 }, if ac { c } else { c }))), "=SUM(A2:A3)+$A$1+LOG10(B3)&\"A1\"");
        assert_eq!(rewrite_refs("=A1+B1", &|r, c, _, _| if c == 0 { None } else { Some((r, c - 1)) }), "=#REF!+A1");
        let mut rows = vec![vec!["1".to_string(), "=A1*2".into()], vec!["2".into(), String::new()], vec!["3".into(), String::new()]];
        fill(&mut rows, 0, 1, 2, 1, true); assert_eq!(rows[2][1], "=A3*2");
        let mut s = vec![vec!["2".to_string()], vec!["4".into()], vec![String::new()], vec![String::new()]];
        series(&mut s, 0, 0, 3, 0); assert_eq!((s[2][0].as_str(), s[3][0].as_str()), ("6", "8"));
        let mut f = vec![vec!["hola Mundo".to_string(), "x".into()]];
        assert_eq!(find(&f, "mundo", (0, 1)), Some((0, 0))); assert_eq!(replace_all(&mut f, "HOLA", "adiós"), 1); assert_eq!(f[0][0], "adiós Mundo");
        let mut g = vec![vec!["=A2".to_string()], vec!["5".into()]]; fix_rows(&mut g, &|r, c| Some((r + 1, c))); assert_eq!(g[0][0], "=A3");
    }
}
