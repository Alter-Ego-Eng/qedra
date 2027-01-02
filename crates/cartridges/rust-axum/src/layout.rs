//! Layout of generated Rust, matching rustfmt's defaults (100 columns, four
//! spaces), so generated code is rustfmt-clean without running rustfmt.

pub const WIDTH: usize = 100;

pub fn pad(indent: usize) -> String {
    " ".repeat(indent)
}

/// rustfmt's default width limits for the inside of a call's parentheses and
/// of an array's brackets.
pub const CALL: usize = 60;
pub const ARRAY: usize = 60;

/// `open item, item close` on one line if it fits at `indent` (and its inside
/// fits in `inner` columns), otherwise one item per line with a trailing
/// comma. The result starts without indentation and ends without a newline.
pub fn list(indent: usize, open: &str, items: &[String], close: &str, inner: usize) -> String {
    let inside = items.join(", ");
    let one = format!("{open}{inside}{close}");
    if indent + one.len() <= WIDTH && inside.len() <= inner && !one.contains('\n') {
        return one;
    }
    let mut s = format!("{open}\n");
    for item in items {
        s.push_str(&format!("{}{item},\n", pad(indent + 4)));
    }
    s.push_str(&format!("{}{close}", pad(indent)));
    s
}

/// A `use` with a list of names, laid out as rustfmt does: on one line if it
/// fits, otherwise filling lines of four-space-indented names. One name has
/// no braces; no name, no `use`.
pub fn use_list(prefix: &str, names: &[String]) -> String {
    match names {
        [] => return String::new(),
        [name] => return format!("use {prefix}{name};"),
        _ => {}
    }
    let one = format!("use {prefix}{{{}}};", names.join(", "));
    if one.len() <= WIDTH {
        return one;
    }
    let mut s = format!("use {prefix}{{\n");
    let mut line = String::new();
    for (i, name) in names.iter().enumerate() {
        let item = format!("{name},");
        // The space after a name counts, but for the last.
        let space = usize::from(i + 1 < names.len());
        if !line.is_empty() && 4 + line.len() + 1 + item.len() + space > WIDTH {
            s.push_str(&format!("    {line}\n"));
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&item);
    }
    s.push_str(&format!("    {line}\n}};"));
    s
}

/// `const NAME: &str = value;`, with the value on its own line when the
/// whole does not fit.
pub fn const_str(name: &str, value: &str) -> String {
    let one = format!("const {name}: &str = {value};");
    // rustfmt moves the value to its own line only when that makes it fit.
    if one.len() <= WIDTH || 4 + value.len() + 1 > WIDTH {
        format!("{one}\n")
    } else {
        format!("const {name}: &str =\n    {value};\n")
    }
}

/// A match arm whose body is one call: on one line if it fits, otherwise
/// with the call's arguments one per line.
pub fn arm(indent: usize, pattern: &str, function: &str, args: &[String]) -> String {
    let inside = args.join(", ");
    let one = format!("{pattern} => {function}({inside}),");
    if indent + one.len() <= WIDTH && inside.len() <= CALL {
        return format!("{}{one}\n", pad(indent));
    }
    let mut s = format!("{}{pattern} => {function}(\n", pad(indent));
    for a in args {
        s.push_str(&format!("{}{a},\n", pad(indent + 4)));
    }
    s.push_str(&format!("{}),\n", pad(indent)));
    s
}

/// A function signature up to the opening brace (included).
pub fn signature(indent: usize, head: &str, params: &[String], ret: &str) -> String {
    let one = format!("{head}({}){ret} {{", params.join(", "));
    if indent + one.len() <= WIDTH {
        return format!("{}{one}\n", pad(indent));
    }
    let mut s = format!("{}{head}(\n", pad(indent));
    for p in params {
        s.push_str(&format!("{}{p},\n", pad(indent + 4)));
    }
    s.push_str(&format!("{}){ret} {{\n", pad(indent)));
    s
}

/// A struct literal or struct definition body: `Name { a, b }` stays on one
/// line only when rustfmt would keep it there (short literals).
pub fn struct_lit(indent: usize, name: &str, fields: &[String]) -> String {
    let one = format!("{name} {{ {} }}", fields.join(", "));
    // rustfmt's struct_lit_width is 18 columns for the fields part.
    if fields.join(", ").len() <= 18 && indent + one.len() <= WIDTH {
        return one;
    }
    let mut s = format!("{name} {{\n");
    for f in fields {
        s.push_str(&format!("{}{f},\n", pad(indent + 4)));
    }
    s.push_str(&format!("{}}}", pad(indent)));
    s
}
