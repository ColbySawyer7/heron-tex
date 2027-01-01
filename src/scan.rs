use std::collections::HashSet;

pub fn at(source: &str, index: usize) -> char {
    source
        .get(index..)
        .and_then(|rest| rest.chars().next())
        .unwrap_or('\0')
}

pub fn prev(source: &str, index: usize) -> char {
    if index == 0 {
        return '\0';
    }
    source
        .get(..index)
        .and_then(|rest| rest.chars().next_back())
        .unwrap_or('\0')
}

pub fn bump(source: &str, index: usize) -> usize {
    if index >= source.len() {
        source.len()
    } else {
        index + at(source, index).len_utf8()
    }
}

pub fn starts_with(source: &str, index: usize, token: &str) -> bool {
    source
        .get(index..)
        .is_some_and(|rest| rest.starts_with(token))
}

pub fn is_letter(ch: char) -> bool {
    ch.is_ascii_alphabetic()
}

pub fn read_group(source: &str, open_index: usize) -> (String, usize) {
    if at(source, open_index) != '{' {
        return (String::new(), open_index);
    }
    let mut depth = 0;
    let mut i = open_index;
    while i < source.len() {
        if at(source, i) == '\\' {
            i = bump(source, bump(source, i));
            continue;
        }
        if at(source, i) == '{' {
            depth += 1;
        }
        if at(source, i) == '}' {
            depth -= 1;
            if depth == 0 {
                return (source[open_index + 1..i].to_string(), i + 1);
            }
        }
        i = bump(source, i);
    }
    (source[open_index + 1..].to_string(), source.len())
}

pub fn read_bracket(source: &str, open_index: usize) -> (String, usize) {
    if at(source, open_index) != '[' {
        return (String::new(), open_index);
    }
    let mut depth = 0;
    let mut i = open_index;
    while i < source.len() {
        if at(source, i) == '\\' {
            i = bump(source, bump(source, i));
            continue;
        }
        if at(source, i) == '[' {
            depth += 1;
        }
        if at(source, i) == ']' {
            depth -= 1;
            if depth == 0 {
                return (source[open_index + 1..i].to_string(), i + 1);
            }
        }
        i = bump(source, i);
    }
    (source[open_index + 1..].to_string(), source.len())
}

pub fn read_command_name(source: &str, start: usize) -> (String, usize) {
    let mut i = start + 1;
    let first = at(source, i);
    if first != '\0' && !is_letter(first) {
        return (first.to_string(), bump(source, i));
    }
    while i < source.len() {
        let ch = at(source, i);
        if ch.is_ascii_alphabetic() || ch == '*' || ch == '@' {
            i = bump(source, i);
        } else {
            break;
        }
    }
    let mut name = source[start + 1..i].to_string();
    if name.ends_with('*') {
        name.pop();
    }
    (name, i)
}

#[derive(Clone, Debug)]
pub struct RawCommand {
    pub name: String,
    pub args: Vec<String>,
    pub optionals: Vec<String>,
    pub raw: String,
    pub end: usize,
}

pub fn read_raw_command(source: &str, start: usize, max_args: i32) -> RawCommand {
    let (name, mut i) = read_command_name(source, start);
    let mut args = Vec::new();
    let mut optionals = Vec::new();
    let limit = if max_args < 0 { 8 } else { max_args as usize };
    while i < source.len() {
        let mut j = i;
        while at(source, j) == ' ' {
            j = bump(source, j);
        }
        if at(source, j) == '[' {
            let (value, end) = read_bracket(source, j);
            optionals.push(value);
            i = end;
            continue;
        }
        if at(source, j) == '{' && args.len() < limit {
            let (value, end) = read_group(source, j);
            args.push(value);
            i = end;
            continue;
        }
        break;
    }
    RawCommand {
        name,
        args,
        optionals,
        raw: source[start..i].to_string(),
        end: i,
    }
}

pub fn skip_space_and_comments(source: &str, mut index: usize) -> usize {
    while index < source.len() {
        if at(source, index) == '%' && prev(source, index) != '\\' {
            while index < source.len() && at(source, index) != '\n' {
                index = bump(source, index);
            }
            continue;
        }
        let ch = at(source, index);
        if ch == ' ' || ch == '\t' || ch == '\r' || ch == '\n' {
            index = bump(source, index);
            continue;
        }
        break;
    }
    index
}

pub fn line_at(content: &str, index: usize) -> usize {
    let mut line = 1;
    let mut i = 0;
    while i < index && i < content.len() {
        if at(content, i) == '\n' {
            line += 1;
        }
        i = bump(content, i);
    }
    line
}

pub fn advance_line(source: &str, from: usize, to: usize, mut line: usize) -> usize {
    let mut i = from;
    while i < to && i < source.len() {
        if at(source, i) == '\n' {
            line += 1;
        }
        i = bump(source, i);
    }
    line
}

pub fn find_unescaped(source: &str, token: char, from: usize) -> Option<usize> {
    let mut i = from;
    while i < source.len() {
        if at(source, i) == token && prev(source, i) != '\\' {
            return Some(i);
        }
        i = bump(source, i);
    }
    None
}

pub fn command_arity(name: &str) -> i32 {
    match name {
        "href" | "textcolor" | "colorbox" | "hyperref" | "setlength" | "addtolength"
        | "setcounter" | "addtocounter" | "settowidth" | "rule" | "parbox" | "raisebox"
        | "scalebox" | "resizebox" | "rotatebox" => 2,
        "specialrule" | "multirow" | "multicolumn" => 3,
        "color" | "pagecolor" | "vspace" | "hspace" | "label" | "index" | "pagestyle"
        | "thispagestyle" | "phantom" | "hphantom" | "vphantom" | "includegraphics" | "url"
        | "nolinkurl" | "cite" | "ref" | "mbox" | "hbox" | "fbox" => 1,
        _ if style_command(name).is_some()
            || cite_command(name)
            || ref_command(name)
            || link_command(name) =>
        {
            if name == "href" || name == "hyperref" {
                2
            } else {
                1
            }
        }
        _ if zero_arg(name)
            || drop_command(name)
            || symbol(name).is_some()
            || name.contains('@') =>
        {
            0
        }
        _ => 1,
    }
}

pub fn style_command(name: &str) -> Option<&'static str> {
    Some(match name {
        "emph" | "textit" | "textsl" | "textnormal" | "textrm" | "textsf" | "textup"
        | "textsuperscript" | "textsubscript" | "mbox" | "hbox" | "fbox" => "emph",
        "textbf" => "bold",
        "textsc" => "smallcaps",
        "texttt" => "code",
        "underline" | "uline" => "underline",
        _ => return None,
    })
}

pub fn decl_command(name: &str) -> Option<&'static str> {
    Some(match name {
        "em" | "it" | "sl" => "emph",
        "bf" => "bold",
        "tt" => "code",
        "sc" => "smallcaps",
        _ => return None,
    })
}

pub fn cite_command(name: &str) -> bool {
    matches!(
        name,
        "cite"
            | "citep"
            | "citet"
            | "citeauthor"
            | "citeyear"
            | "citealp"
            | "citealt"
            | "parencite"
            | "textcite"
            | "autocite"
            | "footcite"
            | "Cite"
            | "Citep"
            | "Citet"
    )
}

pub fn ref_command(name: &str) -> bool {
    matches!(
        name,
        "ref" | "eqref" | "autoref" | "pageref" | "cref" | "Cref" | "nameref" | "vref" | "Vref"
    )
}

pub fn link_command(name: &str) -> bool {
    matches!(name, "href" | "url" | "nolinkurl" | "hyperref")
}

pub fn drop_command(name: &str) -> bool {
    DROP_COMMANDS.contains(&name)
}

pub fn symbol(name: &str) -> Option<&'static str> {
    Some(match name {
        "ldots" | "dots" | "textellipsis" => "…",
        "cdots" => "⋯",
        "LaTeX" | "latex" => "LaTeX",
        "TeX" | "tex" => "TeX",
        "&" => "&",
        "%" => "%",
        "$" => "$",
        "#" => "#",
        "_" => "_",
        "{" => "{",
        "}" => "}",
        "textbackslash" => "\\",
        "textasciitilde" => "~",
        "textasciicircum" => "^",
        "Dag" => "‡",
        "dag" => "†",
        "S" => "§",
        "P" => "¶",
        "copyright" => "©",
        "pounds" => "£",
        "euro" => "€",
        "aa" => "å",
        "AA" => "Å",
        "ae" => "æ",
        "AE" => "Æ",
        "oe" => "œ",
        "OE" => "Œ",
        "o" => "ø",
        "O" => "Ø",
        "ss" => "ß",
        "l" => "ł",
        "L" => "Ł",
        "i" => "ı",
        "j" => "ȷ",
        "-" | "/" => "",
        _ => return None,
    })
}

pub fn accent(mark: &str, letter: &str) -> Option<String> {
    let table: &[(&str, &str)] = match mark {
        "'" => &[
            ("a", "á"),
            ("e", "é"),
            ("i", "í"),
            ("o", "ó"),
            ("u", "ú"),
            ("y", "ý"),
            ("A", "Á"),
            ("E", "É"),
            ("I", "Í"),
            ("O", "Ó"),
            ("U", "Ú"),
            ("c", "ć"),
            ("n", "ń"),
            ("s", "ś"),
            ("z", "ź"),
        ],
        "`" => &[
            ("a", "à"),
            ("e", "è"),
            ("i", "ì"),
            ("o", "ò"),
            ("u", "ù"),
            ("A", "À"),
            ("E", "È"),
            ("I", "Ì"),
            ("O", "Ò"),
            ("U", "Ù"),
        ],
        "^" => &[
            ("a", "â"),
            ("e", "ê"),
            ("i", "î"),
            ("o", "ô"),
            ("u", "û"),
            ("A", "Â"),
            ("E", "Ê"),
            ("I", "Î"),
            ("O", "Ô"),
            ("U", "Û"),
        ],
        "\"" => &[
            ("a", "ä"),
            ("e", "ë"),
            ("i", "ï"),
            ("o", "ö"),
            ("u", "ü"),
            ("y", "ÿ"),
            ("A", "Ä"),
            ("E", "Ë"),
            ("I", "Ï"),
            ("O", "Ö"),
            ("U", "Ü"),
        ],
        "~" => &[
            ("a", "ã"),
            ("n", "ñ"),
            ("o", "õ"),
            ("A", "Ã"),
            ("N", "Ñ"),
            ("O", "Õ"),
        ],
        "=" => &[("a", "ā"), ("e", "ē"), ("i", "ī"), ("o", "ō"), ("u", "ū")],
        "." => &[("z", "ż"), ("Z", "Ż")],
        "v" => &[
            ("c", "č"),
            ("s", "š"),
            ("z", "ž"),
            ("C", "Č"),
            ("S", "Š"),
            ("Z", "Ž"),
            ("r", "ř"),
            ("e", "ě"),
        ],
        "u" => &[("a", "ă"), ("g", "ğ")],
        "H" => &[("o", "ő"), ("u", "ű")],
        "c" => &[("c", "ç"), ("C", "Ç"), ("s", "ş")],
        "k" => &[("a", "ą"), ("e", "ę")],
        "r" => &[("a", "å"), ("u", "ů")],
        _ => return None,
    };
    table
        .iter()
        .find(|(key, _)| *key == letter)
        .map(|(_, value)| (*value).to_string())
}

pub fn math_env(name: &str) -> bool {
    matches!(
        name,
        "equation"
            | "equation*"
            | "align"
            | "align*"
            | "alignat"
            | "alignat*"
            | "gather"
            | "gather*"
            | "multline"
            | "multline*"
            | "eqnarray"
            | "eqnarray*"
            | "displaymath"
            | "flalign"
            | "flalign*"
            | "split"
    )
}

pub fn list_env(name: &str) -> bool {
    matches!(name, "itemize" | "enumerate" | "description" | "inparaenum")
}

pub fn quote_env(name: &str) -> bool {
    matches!(name, "quote" | "quotation" | "displayquote" | "verse")
}

pub fn code_env(name: &str) -> bool {
    matches!(
        name,
        "verbatim" | "verbatim*" | "lstlisting" | "minted" | "alltt"
    )
}

pub fn theorem_env(name: &str) -> bool {
    matches!(
        name,
        "theorem"
            | "lemma"
            | "proposition"
            | "corollary"
            | "definition"
            | "remark"
            | "example"
            | "claim"
            | "proof"
            | "conjecture"
    )
}

#[allow(dead_code)]
pub fn wrap_env(name: &str) -> bool {
    matches!(
        name,
        "center"
            | "flushleft"
            | "flushright"
            | "minipage"
            | "samepage"
            | "sloppypar"
            | "spacing"
            | "adjustwidth"
            | "mdframed"
            | "tcolorbox"
            | "block"
            | "frame"
            | "small"
            | "footnotesize"
            | "scriptsize"
            | "tiny"
            | "large"
            | "Large"
            | "LARGE"
            | "huge"
            | "Huge"
            | "document"
    )
}

fn zero_arg(name: &str) -> bool {
    matches!(
        name,
        "bfseries"
            | "mdseries"
            | "itshape"
            | "scshape"
            | "ttfamily"
            | "rmfamily"
            | "sffamily"
            | "centering"
            | "raggedright"
            | "raggedleft"
            | "small"
            | "footnotesize"
            | "normalsize"
            | "large"
            | "Large"
            | "LARGE"
            | "huge"
            | "Huge"
            | "tiny"
            | "scriptsize"
            | "noindent"
            | "clearpage"
            | "newpage"
            | "pagebreak"
            | "linebreak"
            | "newline"
            | "protect"
            | "leavevmode"
            | "selectfont"
            | "hfill"
            | "vfill"
            | "smallskip"
            | "medskip"
            | "bigskip"
            | "sloppy"
            | "fussy"
            | "quad"
            | "qquad"
            | "indent"
            | "par"
            | "maketitle"
            | "strut"
            | "today"
            | "LaTeX"
            | "TeX"
            | "ldots"
            | "dots"
    )
}

const DROP_COMMANDS: &[&str] = &[
    "label",
    "index",
    "vspace",
    "hspace",
    "smallskip",
    "medskip",
    "bigskip",
    "noindent",
    "clearpage",
    "newpage",
    "pagebreak",
    "linebreak",
    "newline",
    "centering",
    "raggedright",
    "raggedleft",
    "small",
    "footnotesize",
    "normalsize",
    "large",
    "Large",
    "huge",
    "Huge",
    "protect",
    "leavevmode",
    "thanks",
    "orcid",
    "color",
    "pagecolor",
    "pagestyle",
    "thispagestyle",
    "bfseries",
    "mdseries",
    "itshape",
    "scshape",
    "ttfamily",
    "rmfamily",
    "sffamily",
    "LARGE",
    "scriptsize",
    "tiny",
    "selectfont",
    "hfill",
    "vfill",
    "phantom",
    "hphantom",
    "vphantom",
    "addcontentsline",
    "addtocontents",
    "markboth",
    "markright",
    "bibliographystyle",
    "pagenumbering",
    "setcounter",
    "addtocounter",
    "stepcounter",
    "refstepcounter",
    "newlength",
    "setlength",
    "addtolength",
    "settowidth",
    "setlist",
    "graphicspath",
    "captionsetup",
    "hypersetup",
    "usetikzlibrary",
    "tikzset",
    "pgfplotsset",
    "definecolor",
    "colorlet",
    "linespread",
    "sloppy",
    "fussy",
    "allowdisplaybreaks",
    "numberwithin",
    "makeatletter",
    "makeatother",
    "frenchspacing",
    "nonfrenchspacing",
    "indent",
    "par",
    "ignorespaces",
    "unskip",
    "strut",
    "quad",
    "qquad",
    "newblock",
    "hline",
    "toprule",
    "midrule",
    "bottomrule",
    "rule",
    "specialrule",
    "marginpar",
    ",",
    ";",
    ":",
    "!",
    " ",
];

pub fn normalize_path(path: &str) -> String {
    path.trim_start_matches("./").replace('\\', "/")
}

pub fn title_case(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub fn today_label() -> String {
    let (year, month, day) = today_parts();
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    format!(
        "{} {}, {}",
        months[(month as usize).saturating_sub(1).min(11)],
        day,
        year
    )
}

#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
fn today_parts() -> (i32, u32, u32) {
    let date = js_sys::Date::new_0();
    (
        date.get_full_year() as i32,
        date.get_month() + 1,
        date.get_date(),
    )
}

#[cfg(not(all(target_arch = "wasm32", feature = "wasm")))]
fn today_parts() -> (i32, u32, u32) {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    civil_from_days((secs / 86400) as i64)
}

#[cfg(not(all(target_arch = "wasm32", feature = "wasm")))]
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year as i32, m as u32, d as u32)
}

pub fn safe_href(value: &str) -> Option<String> {
    let href = value.trim();
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("https:")
        || lower.starts_with("http:")
        || lower.starts_with("mailto:")
        || href.starts_with('#')
    {
        Some(href.to_string())
    } else {
        None
    }
}

pub fn theorem_envs() -> HashSet<&'static str> {
    [
        "theorem",
        "lemma",
        "proposition",
        "corollary",
        "definition",
        "remark",
        "example",
        "claim",
        "proof",
        "conjecture",
    ]
    .into_iter()
    .collect()
}
