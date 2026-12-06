//! Transpiler converting JavaScript source into safe, GC-free LampScript (`.las`).
//!
//! Because LampScript does not use an automatic garbage collector, JavaScript
//! constructs (`const`, `let`, `var`, `while`, `for`, `document.getElementById`,
//! `setTimeout`, `addEventListener`, `style.*`) are lowered into explicit
//! immutable/mutable `.las` bindings (`let` vs `let x: mod`) and native DOM/Timer calls.

pub fn transpile_js_to_las(js: &str) -> String {
    let mut out = String::from("load std::las::println;\n");
    let preprocessed = preprocess_js(js);

    for stmt in split_statements(&preprocessed) {
        let trimmed = stmt.trim();
        if trimmed.is_empty() {
            continue;
        }
        out.push_str(&transpile_stmt(trimmed));
        out.push('\n');
    }
    out
}

fn preprocess_js(input: &str) -> String {
    // Normalize common JS patterns before statement splitting while preserving strings.
    let mut s = input.to_string();
    // Replace arrow functions `() => {` or `(a, b) => {` with LampScript closures `() {` / `(a, b) {`.
    s = replace_arrow_closures(&s);
    // Replace `function() {` or `function () {` anonymous callbacks with `() {`.
    s = s.replace("function ()", "()").replace("function()", "()");
    // Replace strict equality `===` / `!==`.
    s = s.replace("===", "==").replace("!==", "!=");
    // Replace `console.log(` -> `std::las::println(`.
    s = s.replace("console.log(", "std::las::println(");
    // Replace `document.getElementById(` -> `dom.get(`.
    s = s.replace("document.getElementById(", "dom.get(");
    // Replace `document.createElement(` -> `dom.create(`.
    s = s.replace("document.createElement(", "dom.create(");
    // Replace `.textContent` / `.innerText` -> `.text`.
    s = s.replace(".textContent", ".text").replace(".innerText", ".text");
    // Replace `.setAttribute(` -> `.set_attr(` and `.appendChild(` -> `.append(`.
    s = s
        .replace(".setAttribute(", ".set_attr(")
        .replace(".appendChild(", ".append(")
        .replace(".addEventListener(", ".on(");
    s
}

fn replace_arrow_closures(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut in_str: Option<char> = None;

    while i < chars.len() {
        let ch = chars[i];
        if let Some(q) = in_str {
            out.push(ch);
            if ch == '\\' && i + 1 < chars.len() {
                i += 1;
                out.push(chars[i]);
            } else if ch == q {
                in_str = None;
            }
            i += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_str = Some(ch);
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '=' && i + 1 < chars.len() && chars[i + 1] == '>' {
            // Skip `=>` so `(args) => {` becomes `(args) {`.
            i += 2;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn split_statements(input: &str) -> Vec<String> {
    let mut stmts = Vec::new();
    let mut cur = String::new();
    let mut brace_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut in_str: Option<char> = None;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if let Some(q) = in_str {
            cur.push(ch);
            if ch == '\\' && i + 1 < chars.len() {
                i += 1;
                cur.push(chars[i]);
            } else if ch == q {
                in_str = None;
            }
            i += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_str = Some(ch);
            cur.push(ch);
            i += 1;
            continue;
        }
        // Strip `//` line comments cleanly.
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        match ch {
            '(' => {
                paren_depth += 1;
                cur.push(ch);
            }
            ')' => {
                paren_depth = paren_depth.saturating_sub(1);
                cur.push(ch);
            }
            '{' => {
                brace_depth += 1;
                cur.push(ch);
            }
            '}' => {
                brace_depth = brace_depth.saturating_sub(1);
                cur.push(ch);
                if brace_depth == 0 && paren_depth == 0 {
                    // Check if followed by `;` or `else`.
                    let rest: String = chars[i + 1..].iter().collect();
                    let rest_trim = rest.trim_start();
                    if !rest_trim.starts_with("else") && !rest_trim.starts_with(')') {
                        stmts.push(std::mem::take(&mut cur));
                    }
                }
            }
            ';' if brace_depth == 0 && paren_depth == 0 => {
                stmts.push(std::mem::take(&mut cur));
            }
            _ => cur.push(ch),
        }
        i += 1;
    }

    if !cur.trim().is_empty() {
        stmts.push(cur);
    }
    stmts
}

fn transpile_stmt(stmt: &str) -> String {
    let s = stmt.trim().trim_end_matches(';').trim();
    if s.is_empty() {
        return String::new();
    }

    // `const x = val` -> immutable `let x = val;`
    if let Some(rest) = s.strip_prefix("const ") {
        let converted = transpile_expr_or_block(rest.trim());
        return format!("let {converted};");
    }

    // `let x = val` / `var x = val` -> mutable `let x: mod = val;`
    if let Some(rest) = s.strip_prefix("let ").or_else(|| s.strip_prefix("var ")) {
        let converted = transpile_var_decl_mod(rest.trim());
        return format!("{converted};");
    }

    // `function name(args) { body }` -> `fn name(args) { body }`
    if let Some(rest) = s.strip_prefix("function ")
        && let Some((sig, body)) = split_header_and_brace_body(rest)
    {
        let las_body = transpile_block(body);
        return format!("fn {sig} {{\n{las_body}}}");
    }

    // `while (cond) { body }` -> `loop { if !(cond) { break; } body }`
    if let Some(rest) = s.strip_prefix("while")
        && let Some((cond, body)) = split_paren_header_and_body(rest.trim())
    {
        let las_body = transpile_block(body);
        return format!("loop {{\n  if !({cond}) {{ break; }}\n{las_body}}}");
    }

    // `for (init; cond; step) { body }`
    if let Some(rest) = s.strip_prefix("for")
        && let Some((header, body)) = split_paren_header_and_body(rest.trim())
    {
        let parts: Vec<&str> = header.split(';').collect();
        if parts.len() == 3 {
            let init = transpile_stmt(parts[0]);
            let cond = parts[1].trim();
            let step = transpile_stmt(parts[2]);
            let las_body = transpile_block(body);
            return format!(
                "{init}\nloop {{\n  if !({cond}) {{ break; }}\n{las_body}  {step}\n}}"
            );
        }
    }

    // `if (cond) { ... } else { ... }`
    if s.starts_with("if") && (s[2..].trim_start().starts_with('(') || s[2..].trim_start().starts_with('{')) {
        return transpile_if_chain(s);
    }

    // `setTimeout(cb, ms)` -> `std::las::Time.wait.from_millis(ms, cb);`
    if let Some(inner) = s.strip_prefix("setTimeout(").and_then(|r| r.strip_suffix(')'))
        && let Some((cb, ms)) = split_top_level_two_args(inner)
    {
        let las_cb = transpile_expr_or_block(cb.trim());
        return format!("std::las::Time.wait.from_millis({}, {las_cb});", ms.trim());
    }

    // `el.style.prop = val` -> `el.set_style("prop-kebab", val);`
    if let Some((lhs, rhs)) = split_assignment(s)
        && let Some((obj, prop)) = lhs.split_once(".style.")
    {
        let kebab = camel_to_kebab(prop.trim());
        let las_rhs = transpile_expr_or_block(rhs.trim());
        return format!("{}.set_style(\"{kebab}\", {las_rhs});", obj.trim());
    }

    // `i++` / `i--`
    if let Some(var) = s.strip_suffix("++") {
        let v = var.trim();
        return format!("{v} = {v} + 1;");
    }
    if let Some(var) = s.strip_suffix("--") {
        let v = var.trim();
        return format!("{v} = {v} - 1;");
    }

    // `x += y` / `x -= y`
    if let Some((lhs, rhs)) = s.split_once("+=") {
        let l = lhs.trim();
        let r = transpile_expr_or_block(rhs.trim());
        return format!("{l} = {l} + {r};");
    }
    if let Some((lhs, rhs)) = s.split_once("-=") {
        let l = lhs.trim();
        let r = transpile_expr_or_block(rhs.trim());
        return format!("{l} = {l} - {r};");
    }

    // `return expr`
    if let Some(rest) = s.strip_prefix("return") {
        let expr = rest.trim();
        if expr.is_empty() {
            return "return;".to_string();
        }
        return format!("return {};", transpile_expr_or_block(expr));
    }

    let converted = transpile_expr_or_block(s);
    format!("{converted};")
}

fn transpile_var_decl_mod(decl: &str) -> String {
    if let Some((name, val)) = decl.split_once('=') {
        format!(
            "let {}: mod = {}",
            name.trim(),
            transpile_expr_or_block(val.trim())
        )
    } else {
        format!("let {decl}: mod = null")
    }
}

fn transpile_if_chain(s: &str) -> String {
    // Convert `if (...) { ... }` and preserve `else if` / `else` blocks recursively.
    let rest = s.strip_prefix("if").unwrap().trim();
    let Some((cond, after_cond)) = split_leading_paren(rest) else {
        return s.to_string();
    };
    let Some((then_body, after_then)) = split_leading_brace(after_cond.trim()) else {
        return s.to_string();
    };
    let mut out = format!("if {cond} {{\n{}}}", transpile_block(then_body));
    let tail = after_then.trim();
    if let Some(else_rest) = tail.strip_prefix("else") {
        let er = else_rest.trim();
        if er.starts_with("if") {
            out.push_str(" else ");
            out.push_str(&transpile_if_chain(er));
        } else if let Some((else_body, _)) = split_leading_brace(er) {
            out.push_str(&format!(" else {{\n{}}}", transpile_block(else_body)));
        }
    }
    out
}

fn transpile_block(body: &str) -> String {
    let mut out = String::new();
    for st in split_statements(body) {
        let t = transpile_stmt(st.trim());
        if !t.is_empty() {
            out.push_str("  ");
            out.push_str(&t);
            out.push('\n');
        }
    }
    out
}

fn transpile_expr_or_block(expr: &str) -> String {
    let trimmed = expr.trim();
    // Handle `setTimeout(() { ... }, 2000)` inside expressions too.
    if let Some(inner) = trimmed
        .strip_prefix("setTimeout(")
        .and_then(|r| r.strip_suffix(')'))
        && let Some((cb, ms)) = split_top_level_two_args(inner)
    {
        return format!(
            "std::las::Time.wait.from_millis({}, {})",
            ms.trim(),
            transpile_expr_or_block(cb.trim())
        );
    }

    // Handle inline closure `(args) { body }` -> transpile body statements!
    if trimmed.starts_with('(')
        && let Some((params, after)) = split_leading_paren(trimmed)
        && let Some((body, rest)) = split_leading_brace(after.trim())
        && rest.trim().is_empty()
    {
        let las_body = transpile_block(body);
        return format!("({params}) {{\n{las_body}}}");
    }

    // Handle `.on("click", () { body })`
    if let Some(on_idx) = trimmed.find(".on(")
        && trimmed.ends_with(')')
    {
        let prefix = &trimmed[..on_idx];
        let inner = &trimmed[on_idx + 4..trimmed.len() - 1];
        if let Some((ev, cb)) = split_top_level_two_args(inner) {
            return format!(
                "{prefix}.on({}, {})",
                ev.trim(),
                transpile_expr_or_block(cb.trim())
            );
        }
    }

    trimmed.to_string()
}

fn split_header_and_brace_body(input: &str) -> Option<(&str, &str)> {
    let brace_idx = input.find('{')?;
    let header = input[..brace_idx].trim();
    let (body, _) = split_leading_brace(&input[brace_idx..])?;
    Some((header, body))
}

fn split_paren_header_and_body(input: &str) -> Option<(&str, &str)> {
    let (header, after) = split_leading_paren(input)?;
    let (body, _) = split_leading_brace(after.trim())?;
    Some((header, body))
}

fn split_leading_paren(input: &str) -> Option<(&str, &str)> {
    let s = input.trim_start();
    if !s.starts_with('(') {
        return None;
    }
    let mut depth = 0usize;
    let mut in_str: Option<char> = None;
    let mut prev_esc = false;
    for (idx, ch) in s.char_indices() {
        if let Some(q) = in_str {
            if prev_esc {
                prev_esc = false;
            } else if ch == '\\' {
                prev_esc = true;
            } else if ch == q {
                in_str = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_str = Some(ch);
            continue;
        }
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[1..idx], &s[idx + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

fn split_leading_brace(input: &str) -> Option<(&str, &str)> {
    let s = input.trim_start();
    if !s.starts_with('{') {
        return None;
    }
    let mut depth = 0usize;
    let mut in_str: Option<char> = None;
    let mut prev_esc = false;
    for (idx, ch) in s.char_indices() {
        if let Some(q) = in_str {
            if prev_esc {
                prev_esc = false;
            } else if ch == '\\' {
                prev_esc = true;
            } else if ch == q {
                in_str = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_str = Some(ch);
            continue;
        }
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&s[1..idx], &s[idx + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

fn split_top_level_two_args(input: &str) -> Option<(&str, &str)> {
    let mut paren = 0usize;
    let mut brace = 0usize;
    let mut in_str: Option<char> = None;
    let mut prev_esc = false;
    for (idx, ch) in input.char_indices() {
        if let Some(q) = in_str {
            if prev_esc {
                prev_esc = false;
            } else if ch == '\\' {
                prev_esc = true;
            } else if ch == q {
                in_str = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_str = Some(ch);
            continue;
        }
        match ch {
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '{' => brace += 1,
            '}' => brace = brace.saturating_sub(1),
            ',' if paren == 0 && brace == 0 => {
                return Some((&input[..idx], &input[idx + 1..]));
            }
            _ => {}
        }
    }
    None
}

fn split_assignment(input: &str) -> Option<(&str, &str)> {
    let mut in_str: Option<char> = None;
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if let Some(q) = in_str {
            if ch == '\\' {
                i += 2;
                continue;
            }
            if ch == q {
                in_str = None;
            }
            i += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_str = Some(ch);
            i += 1;
            continue;
        }
        if ch == '=' {
            let prev = if i > 0 { bytes[i - 1] } else { 0 };
            let next = bytes.get(i + 1).copied().unwrap_or(0);
            if !matches!(prev, b'=' | b'!' | b'<' | b'>') && next != b'=' {
                return Some((&input[..i], &input[i + 1..]));
            }
        }
        i += 1;
    }
    None
}

fn camel_to_kebab(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii_uppercase() {
            out.push('-');
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::build_js_via_las;

    #[test]
    fn transpiles_js_dom_and_timer_into_las_bytecode() {
        let js = r##"
            const btn = document.getElementById("btn");
            const label = document.getElementById("status");
            let clicks = 0;
            btn.addEventListener("click", () => {
                clicks++;
                label.textContent = "Clicked!";
                label.style.backgroundColor = "#10b981";
                setTimeout(() => {
                    label.textContent = "Ready";
                }, 1500);
            });
        "##;
        let (las, prog) = build_js_via_las(js).expect("JS -> LAS -> LMP0 should compile");
        assert!(las.contains("let btn = dom.get(\"btn\");"));
        assert!(las.contains("let clicks: mod = 0;"));
        assert!(las.contains("Time.wait.from_millis(1500"));
        assert!(!prog.functions.is_empty());
    }
}
