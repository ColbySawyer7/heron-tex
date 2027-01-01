use crate::model::{
    block_plain_text, flatten_inlines, BibEntry, BlockKind, GraphicKind, InlineStyle, OutlineItem,
    PrettyBlock, PrettyDocument, PrettyFootnote, PrettyGraphic, PrettyInline, PrettySource,
    SourceOrigin,
};
use crate::scan::*;
use regex::Regex;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
struct Macro {
    args: usize,
    optional: Option<String>,
    body: String,
}

#[derive(Clone, Debug)]
struct TheoremDef {
    title: String,
    counter: String,
}

#[derive(Clone, Debug)]
struct LabelInfo {
    text: String,
    kind: String,
}

struct ParseCtx {
    labels: HashMap<String, LabelInfo>,
    cites: HashMap<String, String>,
    bib: Vec<(String, String)>,
    theorems: HashMap<String, TheoremDef>,
    theorem_counts: HashMap<String, usize>,
    section: [usize; 4],
    figure: usize,
    table: usize,
    equation: usize,
    footnotes: Vec<PrettyFootnote>,
    assets: Vec<String>,
    graphic_dirs: Vec<String>,
}

pub fn parse_pretty_document(
    entrypoint: &str,
    files: &[PrettySource],
    assets: &[String],
) -> PrettyDocument {
    let map: HashMap<String, String> = files
        .iter()
        .map(|file| (normalize_path(&file.path), file.content.clone()))
        .collect();
    let root_path = normalize_path(entrypoint);
    let root = map
        .get(&root_path)
        .cloned()
        .or_else(|| files.first().map(|file| file.content.clone()))
        .unwrap_or_default();
    let expanded = expand_inputs(&root, &root_path, &map, &mut HashSet::new());
    let macros = collect_macros(&expanded.content, files);
    let expanded_doc = expand_macros(&expanded.content, &macros, 0);
    let columns = detect_columns(&format!(
        "{root}\n{}",
        files
            .iter()
            .map(|file| file.content.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    ));
    let (preamble, body, body_start) = split_document(&expanded_doc);
    let title_source = format!("{preamble}\n{body}");
    let raw_title = first_nonempty(&[
        read_command_arg(&title_source, "title"),
        read_command_arg(&title_source, "icmltitle"),
        read_command_arg(&title_source, "papertitle"),
    ])
    .unwrap_or_else(|| "Untitled paper".to_string());
    let raw_author = clean_author(
        &first_nonempty(&[
            read_command_arg(&title_source, "author"),
            read_command_arg(&title_source, "icmlauthor"),
        ])
        .unwrap_or_default(),
    );
    let raw_date = read_command_arg(&title_source, "date").replace("\\today", &today_label());
    let mut ctx = create_context(&preamble, &body, files, assets);
    collect_labels(&body, &mut ctx);
    let title_inlines = parse_inlines(&raw_title, &mut ctx);
    let author_inlines = parse_inlines(&raw_author, &mut ctx);
    let date_inlines = parse_inlines(&raw_date, &mut ctx);
    let mut blocks = Vec::new();
    let title = flatten_inlines(&title_inlines);
    let title_line = {
        let line = command_line(&expanded_doc, "title");
        if line == 0 {
            command_line(&expanded_doc, "icmltitle").max(1)
        } else {
            line
        }
    };
    if !title.is_empty() {
        let mut block = PrettyBlock::new(BlockKind::Title, &expanded.path, title_line, title_line);
        block.inlines = Some(title_inlines);
        blocks.push(block);
    }
    let author = flatten_inlines(&author_inlines);
    let author_line = {
        let line = command_line(&expanded_doc, "author");
        if line == 0 {
            let icml = command_line(&expanded_doc, "icmlauthor");
            if icml == 0 {
                title_line
            } else {
                icml
            }
        } else {
            line
        }
    };
    if !author.is_empty() {
        let mut block =
            PrettyBlock::new(BlockKind::Author, &expanded.path, author_line, author_line);
        block.inlines = Some(author_inlines);
        blocks.push(block);
    }
    let date = flatten_inlines(&date_inlines);
    let date_line = {
        let line = command_line(&expanded_doc, "date");
        if line == 0 {
            author_line
        } else {
            line
        }
    };
    if !date.is_empty() && date != today_label() {
        let mut block = PrettyBlock::new(BlockKind::Date, &expanded.path, date_line, date_line);
        block.inlines = Some(date_inlines);
        blocks.push(block);
    }
    parse_body(
        &strip_front_matter(&body),
        &expanded.path,
        body_start,
        &mut blocks,
        &mut ctx,
    );
    if !ctx.bib.is_empty()
        && !blocks
            .iter()
            .any(|item| item.kind == BlockKind::Bibliography)
    {
        blocks.push(bibliography_block(&mut ctx, &expanded.path, 1));
    }
    attach_source_origins(&mut blocks, &expanded.origins, &map, &expanded.content);
    let mut seen = HashSet::new();
    for (index, item) in blocks.iter_mut().enumerate() {
        if !seen.insert(item.id.clone()) {
            item.id = format!("{}-{}-{}", item.id, item.line_start, index);
        }
    }
    let outline = blocks
        .iter()
        .filter(|item| item.kind == BlockKind::Heading)
        .map(|item| OutlineItem {
            id: item.id.clone(),
            level: item.level.unwrap_or(1),
            title: flatten_inlines(item.inlines.as_deref().unwrap_or(&[])),
        })
        .collect();
    PrettyDocument {
        title,
        author,
        date,
        columns,
        blocks,
        footnotes: ctx.footnotes,
        outline,
    }
}

pub fn detect_columns(source: &str) -> u8 {
    let lower = source.to_ascii_lowercase();
    if Regex::new(r"\\documentclass\s*\[[^\]]*twocolumn[^\]]*\]")
        .unwrap()
        .is_match(&lower)
    {
        return 2;
    }
    if source.contains("\\twocolumn") {
        return 2;
    }
    if Regex::new(r"\\documentclass\s*(?:\[[^\]]*\]\s*)?\{IEEEtran\}")
        .unwrap()
        .is_match(source)
    {
        return 2;
    }
    if Regex::new(r"\\documentclass\s*\[[^\]]*(?:sigconf|sigplan|acmsmall)[^\]]*\]\s*\{acmart\}")
        .unwrap()
        .is_match(source)
    {
        return 2;
    }
    1
}

pub fn resolve_graphic_path(spec: &str, assets: &[String], dirs: &[String]) -> Option<String> {
    let clean = spec
        .replace(['"', '\''], "")
        .trim()
        .trim_start_matches("./")
        .to_string();
    let mut names = vec![clean.clone()];
    if !Regex::new(r"\.[a-z0-9]+$")
        .unwrap()
        .is_match(&clean.to_ascii_lowercase())
    {
        for ext in [".png", ".jpg", ".jpeg", ".gif", ".svg", ".pdf", ".eps"] {
            names.push(format!("{clean}{ext}"));
        }
    }
    let mut candidates = HashSet::new();
    for name in names {
        candidates.insert(normalize_path(&name));
        for dir in dirs {
            let prefix = if dir.ends_with('/') {
                dir.clone()
            } else {
                format!("{dir}/")
            };
            candidates.insert(normalize_path(&format!("{prefix}{name}")));
        }
    }
    let available: HashMap<String, String> = assets
        .iter()
        .map(|path| {
            (
                normalize_path(path).to_ascii_lowercase(),
                normalize_path(path),
            )
        })
        .collect();
    for candidate in candidates {
        if let Some(hit) = available.get(&candidate.to_ascii_lowercase()) {
            return Some(hit.clone());
        }
    }
    let base = clean.split('/').next_back()?.to_ascii_lowercase();
    for path in assets {
        let file = path
            .split('/')
            .next_back()
            .unwrap_or("")
            .to_ascii_lowercase();
        if file == base
            || file
                .rsplit_once('.')
                .map(|(stem, _)| stem.to_string())
                .unwrap_or(file.clone())
                == base
        {
            return Some(path.clone());
        }
    }
    None
}

fn first_nonempty(values: &[String]) -> Option<String> {
    values.iter().find(|value| !value.is_empty()).cloned()
}

fn create_context(
    preamble: &str,
    body: &str,
    files: &[PrettySource],
    assets: &[String],
) -> ParseCtx {
    let theorems = collect_theorems(preamble);
    let bib = collect_bibliography(body, files);
    let mut cites = HashMap::new();
    for (index, (key, _)) in bib.iter().enumerate() {
        cites.insert(key.clone(), (index + 1).to_string());
    }
    ParseCtx {
        labels: HashMap::new(),
        cites,
        bib,
        theorems,
        theorem_counts: HashMap::new(),
        section: [0, 0, 0, 0],
        figure: 0,
        table: 0,
        equation: 0,
        footnotes: Vec::new(),
        assets: assets.to_vec(),
        graphic_dirs: collect_graphic_dirs(preamble),
    }
}

fn bibliography_block(ctx: &mut ParseCtx, source_path: &str, line: usize) -> PrettyBlock {
    let entries = ctx
        .bib
        .clone()
        .into_iter()
        .map(|(key, body)| BibEntry {
            number: ctx.cites.get(&key).cloned().unwrap_or_default(),
            inlines: parse_inlines(&body, ctx),
            key,
        })
        .collect();
    let mut block = PrettyBlock::new(BlockKind::Bibliography, source_path, line, line);
    block.id = "bibliography".into();
    block.inlines = Some(Vec::new());
    block.entries = Some(entries);
    block
}

struct Expanded {
    path: String,
    content: String,
    origins: Vec<SourceOrigin>,
}

fn expand_inputs(
    content: &str,
    path: &str,
    files: &HashMap<String, String>,
    seen: &mut HashSet<String>,
) -> Expanded {
    if seen.contains(path) || seen.len() > 32 {
        return Expanded {
            path: path.to_string(),
            content: content.to_string(),
            origins: origins_for(content, path),
        };
    }
    seen.insert(path.to_string());
    let mut out = String::new();
    let mut origins = Vec::new();
    let mut at_line_start = true;
    let mut line = 1;
    let mut i = 0;
    while i < content.len() {
        if at(content, i) == '%' && prev(content, i) != '\\' {
            let end = content[i..]
                .find('\n')
                .map(|n| i + n)
                .unwrap_or(content.len());
            emit(
                &mut out,
                &mut origins,
                &mut at_line_start,
                &content[i..end],
                |_| SourceOrigin {
                    path: path.to_string(),
                    line,
                },
            );
            i = end;
            continue;
        }
        if starts_with(content, i, "\\input")
            || starts_with(content, i, "\\include")
            || starts_with(content, i, "\\subfile")
            || starts_with(content, i, "\\InputIfFileExists")
        {
            let command = read_raw_command(content, i, 1);
            let spec = command.args.first().cloned().unwrap_or_default();
            let mut replaced = None;
            for candidate in resolve_input(path, &spec) {
                if let Some(found) = files.get(&candidate) {
                    replaced = Some(expand_inputs(found, &candidate, files, seen));
                    break;
                }
            }
            if let Some(included) = replaced {
                emit(
                    &mut out,
                    &mut origins,
                    &mut at_line_start,
                    &included.content,
                    |index| {
                        included
                            .origins
                            .get(line_index(&included.content, index))
                            .cloned()
                            .unwrap_or(SourceOrigin {
                                path: path.to_string(),
                                line,
                            })
                    },
                );
            } else {
                emit(
                    &mut out,
                    &mut origins,
                    &mut at_line_start,
                    &command.raw,
                    |_| SourceOrigin {
                        path: path.to_string(),
                        line,
                    },
                );
            }
            line += command.raw.matches('\n').count();
            i = command.end;
            continue;
        }
        let ch = at(content, i);
        emit(
            &mut out,
            &mut origins,
            &mut at_line_start,
            &ch.to_string(),
            |_| SourceOrigin {
                path: path.to_string(),
                line,
            },
        );
        if ch == '\n' {
            line += 1;
        }
        i = bump(content, i);
    }
    if origins.is_empty() {
        origins.push(SourceOrigin {
            path: path.to_string(),
            line: 1,
        });
    }
    if out.ends_with('\n') && origins.len() < out.split('\n').count() {
        origins.push(origins.last().cloned().unwrap_or(SourceOrigin {
            path: path.to_string(),
            line,
        }));
    }
    Expanded {
        path: path.to_string(),
        content: out,
        origins,
    }
}

fn emit(
    out: &mut String,
    origins: &mut Vec<SourceOrigin>,
    at_line_start: &mut bool,
    text: &str,
    origin_at: impl Fn(usize) -> SourceOrigin,
) {
    for (index, ch) in text.char_indices() {
        if *at_line_start {
            origins.push(origin_at(index));
            *at_line_start = false;
        }
        out.push(ch);
        if ch == '\n' {
            *at_line_start = true;
        }
    }
}

fn origins_for(content: &str, path: &str) -> Vec<SourceOrigin> {
    let mut origins = vec![SourceOrigin {
        path: path.to_string(),
        line: 1,
    }];
    let mut line = 1;
    for ch in content.chars() {
        if ch == '\n' {
            line += 1;
            origins.push(SourceOrigin {
                path: path.to_string(),
                line,
            });
        }
    }
    origins
}

fn line_index(content: &str, index: usize) -> usize {
    content[..index.min(content.len())]
        .bytes()
        .filter(|b| *b == b'\n')
        .count()
}

fn resolve_input(from_path: &str, spec: &str) -> Vec<String> {
    let clean = spec.replace(['"', '\''], "").trim().to_string();
    let with_ext = if Regex::new(r"\.[a-z0-9]+$")
        .unwrap()
        .is_match(&clean.to_ascii_lowercase())
    {
        clean.clone()
    } else {
        format!("{clean}.tex")
    };
    let dir = from_path
        .rfind('/')
        .map(|idx| &from_path[..=idx])
        .unwrap_or("");
    vec![
        normalize_path(&with_ext),
        normalize_path(&format!("{dir}{with_ext}")),
        normalize_path(&clean),
        normalize_path(&format!("{clean}.tex")),
    ]
}

fn attach_source_origins(
    blocks: &mut [PrettyBlock],
    origins: &[SourceOrigin],
    files: &HashMap<String, String>,
    expanded: &str,
) {
    for item in blocks {
        let start = origins.get(item.line_start.saturating_sub(1));
        let end = origins.get(item.line_end.saturating_sub(1)).or(start);
        let Some(start) = start else { continue };
        item.source_path = start.path.clone();
        let same_file = end.map(|value| value.path == start.path).unwrap_or(true);
        item.line_start = start.line;
        item.line_end = if same_file {
            end.map(|value| value.line.max(start.line))
                .unwrap_or(start.line)
        } else {
            start.line
        };
        let source = files.get(&start.path).map(String::as_str).unwrap_or("");
        let sliced = slice_lines(source, item.line_start, item.line_end);
        item.raw_tex = Some(if sliced.is_empty() {
            slice_lines(expanded, item.line_start, item.line_end)
        } else {
            sliced
        });
    }
}

fn slice_lines(source: &str, start: usize, end: usize) -> String {
    let lines: Vec<&str> = source.split('\n').collect();
    let from = start.saturating_sub(1);
    let to = end.max(start).min(lines.len());
    lines.get(from..to).unwrap_or(&[]).join("\n")
}

fn collect_macros(document: &str, files: &[PrettySource]) -> HashMap<String, Macro> {
    let mut macros = HashMap::new();
    collect_macros_from(document, &mut macros);
    for file in files {
        let lower = file.path.to_ascii_lowercase();
        if lower.ends_with(".tex") || lower.ends_with(".ltx") {
            collect_macros_from(&file.content, &mut macros);
        }
    }
    macros
}

fn keep_macro(name: &str, macro_def: &Macro) -> bool {
    if name.is_empty() || name.contains('@') {
        return false;
    }
    if style_command(name).is_some()
        || drop_command(name)
        || cite_command(name)
        || ref_command(name)
        || link_command(name)
    {
        return false;
    }
    if matches!(
        name,
        "begin"
            | "end"
            | "title"
            | "author"
            | "date"
            | "maketitle"
            | "section"
            | "subsection"
            | "subsubsection"
            | "paragraph"
            | "item"
            | "caption"
            | "label"
            | "footnote"
            | "thanks"
            | "hspace"
            | "vspace"
    ) {
        return false;
    }
    if macro_body_calls(&macro_def.body, name) {
        return false;
    }
    true
}

fn macro_body_calls(body: &str, name: &str) -> bool {
    let token = format!("\\{name}");
    let mut search = 0;
    while let Some(rel) = body[search..].find(&token) {
        let at = search + rel;
        let next = body[at + token.len()..].chars().next();
        if next.map(|ch| !ch.is_ascii_alphabetic()).unwrap_or(true) {
            return true;
        }
        search = at + token.len();
    }
    false
}

fn collect_macros_from(source: &str, macros: &mut HashMap<String, Macro>) {
    let mut i = 0;
    while i < source.len() {
        if at(source, i) == '%' && prev(source, i) != '\\' {
            while i < source.len() && at(source, i) != '\n' {
                i = bump(source, i);
            }
            continue;
        }
        if starts_with(source, i, "\\newcommand")
            || starts_with(source, i, "\\renewcommand")
            || starts_with(source, i, "\\providecommand")
            || starts_with(source, i, "\\DeclareRobustCommand")
        {
            if let Some((name, macro_def, end)) = read_macro_def(source, i) {
                if keep_macro(&name, &macro_def)
                    && (!starts_with(source, i, "\\providecommand") || !macros.contains_key(&name))
                {
                    macros.insert(name, macro_def);
                }
                i = end;
                continue;
            }
        }
        if starts_with(source, i, "\\def") && !is_letter(at(source, i + 4)) {
            if let Some((name, macro_def, end)) = read_def(source, i) {
                if keep_macro(&name, &macro_def) {
                    macros.insert(name, macro_def);
                }
                i = end;
                continue;
            }
        }
        if starts_with(source, i, "\\DeclareMathOperator") {
            let command = read_raw_command(source, i, 2);
            let name = command
                .args
                .first()
                .cloned()
                .unwrap_or_default()
                .trim_start_matches('\\')
                .to_string();
            let body = command.args.get(1).cloned().unwrap_or_else(|| name.clone());
            if !name.is_empty() {
                macros.insert(
                    name,
                    Macro {
                        args: 0,
                        optional: None,
                        body: format!("\\operatorname{{{body}}}"),
                    },
                );
            }
            i = command.end;
            continue;
        }
        i = bump(source, i);
    }
}

fn read_macro_def(source: &str, start: usize) -> Option<(String, Macro, usize)> {
    let mut i = read_command_name(source, start).1;
    while at(source, i) == ' ' {
        i = bump(source, i);
    }
    let mut name = String::new();
    if at(source, i) == '{' {
        let (value, end) = read_group(source, i);
        name = value.trim_start_matches('\\').to_string();
        i = end;
    } else if at(source, i) == '\\' {
        let named = read_command_name(source, i);
        name = named.0;
        i = named.1;
    }
    if name.is_empty() {
        return None;
    }
    while at(source, i) == ' ' {
        i = bump(source, i);
    }
    let mut args = 0;
    let mut optional = None;
    if at(source, i) == '[' {
        let close = source[i + 1..]
            .find(']')
            .map(|n| i + 1 + n)
            .unwrap_or(source.len());
        args = source[i + 1..close].parse().unwrap_or(0);
        i = if close < source.len() {
            close + 1
        } else {
            source.len()
        };
        while at(source, i) == ' ' {
            i = bump(source, i);
        }
        if at(source, i) == '[' {
            let group = read_bracket(source, i);
            optional = Some(group.0);
            i = group.1;
            while at(source, i) == ' ' {
                i = bump(source, i);
            }
        }
    }
    if at(source, i) != '{' {
        return None;
    }
    let (body, end) = read_group(source, i);
    Some((
        name,
        Macro {
            args,
            optional,
            body,
        },
        end,
    ))
}

fn read_def(source: &str, start: usize) -> Option<(String, Macro, usize)> {
    let mut i = start + 4;
    while at(source, i) == ' ' {
        i = bump(source, i);
    }
    if at(source, i) != '\\' {
        return None;
    }
    let (name, mut next) = read_command_name(source, i);
    i = next;
    let mut args = 0;
    while at(source, i) == '#' {
        args += 1;
        i = bump(source, bump(source, i));
    }
    while at(source, i) == ' ' {
        i = bump(source, i);
    }
    if at(source, i) != '{' {
        return None;
    }
    let (body, end) = read_group(source, i);
    next = end;
    Some((
        name,
        Macro {
            args,
            optional: None,
            body,
        },
        next,
    ))
}

fn expand_macros(source: &str, macros: &HashMap<String, Macro>, depth: usize) -> String {
    if depth > 12 || macros.is_empty() {
        return source.to_string();
    }
    let mut out = String::new();
    let mut i = 0;
    while i < source.len() {
        if at(source, i) == '%' && prev(source, i) != '\\' {
            let end = source[i..]
                .find('\n')
                .map(|n| i + n)
                .unwrap_or(source.len());
            out.push_str(&source[i..end]);
            i = end;
            continue;
        }
        if at(source, i) == '\\' && is_letter(at(source, i + 1)) {
            let (name, named_end) = read_command_name(source, i);
            let macro_def = macros.get(&name);
            let command = read_raw_command(
                source,
                i,
                macro_def
                    .map(|item| item.args as i32)
                    .unwrap_or_else(|| command_arity(&name)),
            );
            let Some(macro_def) = macro_def else {
                out.push_str(&source[i..named_end]);
                i = named_end;
                continue;
            };
            let mut args = command.args.clone();
            let mut end = command.end;
            if macro_def.optional.is_some() && args.is_empty() {
                args.push(macro_def.optional.clone().unwrap_or_default());
            }
            while args.len() < macro_def.args {
                while at(source, end) == ' ' {
                    end = bump(source, end);
                }
                if at(source, end) == '[' && args.is_empty() && macro_def.optional.is_some() {
                    let group = read_bracket(source, end);
                    args.push(group.0);
                    end = group.1;
                    continue;
                }
                if at(source, end) != '{' {
                    args.push(macro_def.optional.clone().unwrap_or_default());
                    continue;
                }
                let group = read_group(source, end);
                args.push(group.0);
                end = group.1;
            }
            let mut body = macro_def.body.clone();
            for (n, arg) in args.iter().enumerate() {
                body = body.replace(&format!("#{}", n + 1), arg);
            }
            out.push_str(&expand_macros(&body, macros, depth + 1));
            i = end;
            continue;
        }
        out.push(at(source, i));
        i = bump(source, i);
    }
    out
}

fn collect_theorems(preamble: &str) -> HashMap<String, TheoremDef> {
    let mut theorems = HashMap::new();
    for name in theorem_envs() {
        theorems.insert(
            name.to_string(),
            TheoremDef {
                title: title_case(name),
                counter: if name == "proof" {
                    "proof".into()
                } else {
                    "theorem".into()
                },
            },
        );
    }
    let re = Regex::new(
        r"\\newtheorem\*?\{([a-zA-Z*]+)\}(?:\[([a-zA-Z*]+)\])?\{([^}]*)\}(?:\[([a-zA-Z*]+)\])?",
    )
    .unwrap();
    for caps in re.captures_iter(preamble) {
        let env = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
        let shared = caps
            .get(2)
            .or_else(|| caps.get(4))
            .map(|m| m.as_str())
            .unwrap_or(&env)
            .to_string();
        let title = caps
            .get(3)
            .map(|m| m.as_str())
            .filter(|v| !v.is_empty())
            .unwrap_or("")
            .to_string();
        theorems.insert(
            env.clone(),
            TheoremDef {
                title: if title.is_empty() {
                    title_case(&env)
                } else {
                    title
                },
                counter: shared,
            },
        );
    }
    theorems
}

fn collect_graphic_dirs(preamble: &str) -> Vec<String> {
    let mut dirs = vec![String::new()];
    if let Some(caps) = Regex::new(r"\\graphicspath\{([\s\S]*?)\}")
        .unwrap()
        .captures(preamble)
    {
        for item in Regex::new(r"\{([^}]+)\}")
            .unwrap()
            .captures_iter(caps.get(1).map(|m| m.as_str()).unwrap_or(""))
        {
            dirs.push(item.get(1).map(|m| m.as_str()).unwrap_or("").to_string());
        }
    }
    dirs
}

fn collect_bibliography(body: &str, files: &[PrettySource]) -> Vec<(String, String)> {
    if let Some(env) = extract_env(body, "thebibliography") {
        return parse_bibitems(&env);
    }
    if let Some(bbl) = files
        .iter()
        .find(|file| file.path.to_ascii_lowercase().ends_with(".bbl"))
    {
        if let Some(nested) = extract_env(&bbl.content, "thebibliography") {
            return parse_bibitems(&nested);
        }
        let items = parse_bibitems(&bbl.content);
        if !items.is_empty() {
            return items;
        }
    }
    if let Some(bib) = files
        .iter()
        .find(|file| file.path.to_ascii_lowercase().ends_with(".bib"))
    {
        return parse_bibtex(&bib.content);
    }
    Vec::new()
}

fn parse_bibitems(source: &str) -> Vec<(String, String)> {
    let re = Regex::new(r"\\bibitem(?:\[[^\]]*\])?\{([^}]+)\}").unwrap();
    let end_re = Regex::new(r"\\end\{thebibliography\}[\s\S]*$").unwrap();
    let matches: Vec<_> = re.captures_iter(source).collect();
    let mut items = Vec::new();
    for (index, caps) in matches.iter().enumerate() {
        let full = caps.get(0).unwrap();
        let start = full.end();
        let end = matches
            .get(index + 1)
            .and_then(|next| next.get(0).map(|m| m.start()))
            .unwrap_or(source.len());
        let body = end_re.replace(&source[start..end], "").trim().to_string();
        items.push((
            caps.get(1)
                .map(|m| m.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
            body,
        ));
    }
    items
}

fn parse_bibtex(source: &str) -> Vec<(String, String)> {
    let re = Regex::new(r"@\w+\s*\{\s*([^,\s]+)\s*,([\s\S]*?)\n\}").unwrap();
    let field_re = Regex::new(r#"(\w+)\s*=\s*(\{[\s\S]*?\}|"[^"]*"|\d+)"#).unwrap();
    let mut items = Vec::new();
    for caps in re.captures_iter(source) {
        let mut fields = HashMap::new();
        for field in field_re.captures_iter(caps.get(2).map(|m| m.as_str()).unwrap_or("")) {
            let value = field.get(2).map(|m| m.as_str()).unwrap_or("");
            let trimmed = value
                .trim_start_matches('{')
                .trim_end_matches('}')
                .trim_start_matches('"')
                .trim_end_matches('"')
                .trim();
            fields.insert(
                field
                    .get(1)
                    .map(|m| m.as_str())
                    .unwrap_or("")
                    .to_ascii_lowercase(),
                trimmed.to_string(),
            );
        }
        let author = fields
            .get("author")
            .or_else(|| fields.get("editor"))
            .cloned()
            .unwrap_or_default();
        let title = fields.get("title").cloned().unwrap_or_default();
        let venue = fields
            .get("journal")
            .or_else(|| fields.get("booktitle"))
            .or_else(|| fields.get("publisher"))
            .cloned()
            .unwrap_or_default();
        let year = fields.get("year").cloned().unwrap_or_default();
        let url = fields
            .get("url")
            .cloned()
            .or_else(|| {
                fields
                    .get("doi")
                    .map(|doi| format!("https://doi.org/{doi}"))
            })
            .unwrap_or_default();
        let body = [
            author,
            if title.is_empty() {
                String::new()
            } else {
                format!("\\emph{{{title}}}")
            },
            venue,
            year,
            if url.is_empty() {
                String::new()
            } else {
                format!("\\url{{{url}}}")
            },
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(". ");
        items.push((
            caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string(),
            body,
        ));
    }
    items
}

fn extract_env(source: &str, name: &str) -> Option<String> {
    let begin_token = format!("\\begin{{{name}}}");
    let begin = source.find(&begin_token)?;
    let open = begin + begin_token.len();
    let end_token = format!("\\end{{{name}}}");
    let close = source[open..]
        .find(&end_token)
        .map(|n| open + n)
        .unwrap_or(source.len());
    Some(source[open..close].to_string())
}

fn collect_labels(body: &str, ctx: &mut ParseCtx) {
    let mut section = [0usize; 4];
    let mut figure = 0;
    let mut table = 0;
    let mut equation = 0;
    let mut theorem_counts: HashMap<String, usize> = HashMap::new();
    let mut last: Option<LabelInfo> = None;
    let mut i = 0;
    while i < body.len() {
        if at(body, i) == '%' && prev(body, i) != '\\' {
            while i < body.len() && at(body, i) != '\n' {
                i = bump(body, i);
            }
            continue;
        }
        if let Some(heading) = match_heading(body, i) {
            let idx = heading.level.saturating_sub(1) as usize;
            if idx < section.len() {
                section[idx] += 1;
                for count in section.iter_mut().skip(idx + 1) {
                    *count = 0;
                }
                last = Some(LabelInfo {
                    text: section[..=idx]
                        .iter()
                        .map(|n| n.to_string())
                        .collect::<Vec<_>>()
                        .join("."),
                    kind: "Section".into(),
                });
            }
            i = heading.end;
            continue;
        }
        if starts_with(body, i, "\\begin{") {
            let Some(env) = match_env(body, i) else {
                i = bump(body, i);
                continue;
            };
            let numbered = matches!(
                env.name.as_str(),
                "figure" | "figure*" | "wrapfigure" | "table" | "table*"
            ) || (math_env(&env.name) && !env.name.ends_with('*'))
                || (ctx.theorems.contains_key(&env.name) && env.name != "proof");
            if matches!(env.name.as_str(), "figure" | "figure*" | "wrapfigure") {
                figure += 1;
                last = Some(LabelInfo {
                    text: figure.to_string(),
                    kind: "Figure".into(),
                });
                remember_labels(&env.body, last.as_ref().unwrap(), ctx);
            } else if matches!(env.name.as_str(), "table" | "table*") {
                table += 1;
                last = Some(LabelInfo {
                    text: table.to_string(),
                    kind: "Table".into(),
                });
                remember_labels(&env.body, last.as_ref().unwrap(), ctx);
            } else if math_env(&env.name) && !env.name.ends_with('*') {
                equation += 1;
                last = Some(LabelInfo {
                    text: equation.to_string(),
                    kind: "Equation".into(),
                });
                remember_labels(&env.body, last.as_ref().unwrap(), ctx);
            } else if ctx.theorems.contains_key(&env.name) && env.name != "proof" {
                let def = ctx.theorems.get(&env.name).cloned().unwrap();
                let next = theorem_counts.get(&def.counter).copied().unwrap_or(0) + 1;
                theorem_counts.insert(def.counter, next);
                last = Some(LabelInfo {
                    text: next.to_string(),
                    kind: def.title,
                });
                remember_labels(&env.body, last.as_ref().unwrap(), ctx);
                if !env.option.is_empty() {
                    remember_labels(&env.option, last.as_ref().unwrap(), ctx);
                }
            }
            if numbered {
                i = env.end;
                continue;
            }
            let begin_end = body[i..].find('}').map(|n| i + n + 1).unwrap_or(i + 1);
            i = begin_end;
            if !env.option.is_empty() {
                while at(body, i) == ' ' {
                    i = bump(body, i);
                }
                if at(body, i) == '[' {
                    i = read_bracket(body, i).1;
                }
            }
            continue;
        }
        if starts_with(body, i, "\\label") {
            let command = read_raw_command(body, i, 1);
            if let (Some(key), Some(info)) = (command.args.first(), last.as_ref()) {
                ctx.labels.insert(key.clone(), info.clone());
            }
            i = command.end;
            continue;
        }
        i = bump(body, i);
    }
}

fn remember_labels(source: &str, info: &LabelInfo, ctx: &mut ParseCtx) {
    for caps in Regex::new(r"\\label\{([^}]+)\}")
        .unwrap()
        .captures_iter(source)
    {
        ctx.labels.insert(
            caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string(),
            info.clone(),
        );
    }
}

fn split_document(content: &str) -> (String, String, usize) {
    let Some(begin) = content.find("\\begin{document}") else {
        return (String::new(), content.to_string(), 1);
    };
    let preamble = content[..begin].to_string();
    let after = begin + "\\begin{document}".len();
    let end = content[after..].find("\\end{document}").map(|n| after + n);
    let body = match end {
        Some(end) => content[after..end].to_string(),
        None => content[after..].to_string(),
    };
    (preamble, body, line_at(content, after))
}

fn command_line(content: &str, name: &str) -> usize {
    let re = Regex::new(&format!(r"\\{}\b", regex::escape(name))).unwrap();
    re.find(content)
        .map(|m| line_at(content, m.start()))
        .unwrap_or(0)
}

fn read_command_arg(source: &str, name: &str) -> String {
    let mut i = 0;
    while i < source.len() {
        if at(source, i) == '%' && prev(source, i) != '\\' {
            while i < source.len() && at(source, i) != '\n' {
                i = bump(source, i);
            }
            continue;
        }
        if starts_with(source, i, &format!("\\{name}")) {
            let next = at(source, i + 1 + name.len());
            if !next.is_ascii_alphabetic() && next != '@' {
                return read_raw_command(source, i, 1)
                    .args
                    .first()
                    .cloned()
                    .unwrap_or_default();
            }
        }
        i = bump(source, i);
    }
    String::new()
}

fn strip_front_matter(body: &str) -> String {
    let mut next = body.to_string();
    for name in [
        "title",
        "author",
        "date",
        "icmltitle",
        "icmlauthor",
        "papertitle",
    ] {
        next = strip_command(&next, name);
    }
    next.replace("\\maketitle", "")
}

fn strip_command(source: &str, name: &str) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < source.len() {
        if at(source, i) == '%' && prev(source, i) != '\\' {
            let end = source[i..]
                .find('\n')
                .map(|n| i + n)
                .unwrap_or(source.len());
            out.push_str(&source[i..end]);
            i = end;
            continue;
        }
        if starts_with(source, i, &format!("\\{name}")) {
            let next = at(source, i + 1 + name.len());
            if !next.is_ascii_alphabetic() && next != '@' {
                i = read_raw_command(source, i, 1).end;
                continue;
            }
        }
        out.push(at(source, i));
        i = bump(source, i);
    }
    out
}

fn clean_author(source: &str) -> String {
    let stripped = strip_command(
        &strip_command(
            &strip_command(&strip_command(source, "thanks"), "footnote"),
            "footnotemark",
        ),
        "hspace",
    );
    let mut next = stripped
        .replace("\\And", "\\\\")
        .replace("\\AND", "\\\\")
        .replace("\\and", "\\\\");
    next = Regex::new(r"\\texttt\{([^{}]*)\}")
        .unwrap()
        .replace_all(&next, "$1")
        .into_owned();
    next = next
        .trim_matches(|ch: char| ch.is_whitespace() || ch == ',')
        .to_string();
    next = next
        .replace("\\IEEEauthorblockN", "\\\\")
        .replace("\\IEEEauthorblockA", "\\\\");
    next = Regex::new(r"\\(?:inst|instituion|affiliation|affil)\b")
        .unwrap()
        .replace_all(&next, " ")
        .into_owned();
    next = Regex::new(r"\^\s*\{?[^}\s]+\}?")
        .unwrap()
        .replace_all(&next, "")
        .into_owned();
    next = Regex::new(r"\\\\(?:\[[^\]]*\])?")
        .unwrap()
        .replace_all(&next, "\\\\")
        .into_owned();
    Regex::new(r"([a-z]\.)([A-Z])")
        .unwrap()
        .replace_all(&next, "$1 $2")
        .into_owned()
}

fn parse_body(
    body: &str,
    source_path: &str,
    start_line: usize,
    blocks: &mut Vec<PrettyBlock>,
    ctx: &mut ParseCtx,
) {
    let mut i = 0;
    let mut line = start_line;
    let mut paragraph = String::new();
    let mut paragraph_start = start_line;

    let flush = |paragraph: &mut String,
                 paragraph_start: usize,
                 end_line: usize,
                 blocks: &mut Vec<PrettyBlock>,
                 ctx: &mut ParseCtx| {
        let text = paragraph.trim().to_string();
        paragraph.clear();
        if text.is_empty() {
            return;
        }
        let inlines = parse_inlines(&text, ctx);
        if !flatten_inlines(&inlines).is_empty()
            || inlines.iter().any(|item| {
                matches!(
                    item,
                    PrettyInline::Math { .. }
                        | PrettyInline::Link { .. }
                        | PrettyInline::Cite { .. }
                        | PrettyInline::Ref { .. }
                )
            })
        {
            let mut block =
                PrettyBlock::new(BlockKind::Paragraph, source_path, paragraph_start, end_line);
            block.inlines = Some(inlines);
            blocks.push(block);
        }
    };

    while i < body.len() {
        if paragraph.is_empty() {
            i = skip_space_and_comments(body, i);
            line = start_line + line_at(body, i).saturating_sub(1);
        } else if at(body, i) == '%' && prev(body, i) != '\\' {
            while i < body.len() && at(body, i) != '\n' {
                i = bump(body, i);
            }
            continue;
        }
        if i >= body.len() {
            break;
        }
        if starts_with(body, i, "\\maketitle") {
            i += "\\maketitle".len();
            continue;
        }
        if let Some(heading) = match_heading(body, i) {
            flush(&mut paragraph, paragraph_start, line, blocks, ctx);
            bump_section(ctx, heading.level);
            let label = read_following_label(body, heading.end);
            let mut block = PrettyBlock::new(BlockKind::Heading, source_path, line, line);
            block.inlines = Some(parse_inlines(&heading.title, ctx));
            block.id = label
                .as_ref()
                .map(|item| format!("label-{}", item.0))
                .unwrap_or_else(|| {
                    format!(
                        "sec-{}-{}",
                        blocks.len(),
                        heading.title.chars().take(24).collect::<String>()
                    )
                });
            block.level = Some(heading.level);
            block.label = label.as_ref().map(|item| item.0.clone());
            block.number = Some(
                ctx.section[..heading.level as usize]
                    .iter()
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join("."),
            );
            blocks.push(block);
            i = label.map(|item| item.1).unwrap_or(heading.end);
            line = start_line + line_at(body, i).saturating_sub(1);
            paragraph_start = line;
            continue;
        }
        if (starts_with(body, i, "\\bibliography") && !starts_with(body, i, "\\bibliographystyle"))
            || starts_with(body, i, "\\printbibliography")
        {
            flush(&mut paragraph, paragraph_start, line, blocks, ctx);
            let command = read_raw_command(body, i, 1);
            if !ctx.bib.is_empty() {
                blocks.push(bibliography_block(ctx, source_path, line));
            }
            i = command.end;
            continue;
        }
        if starts_with(body, i, "\\includegraphics") {
            flush(&mut paragraph, paragraph_start, line, blocks, ctx);
            let command = read_raw_command(body, i, 1);
            let mut block = PrettyBlock::new(BlockKind::Figure, source_path, line, line);
            block.inlines = Some(Vec::new());
            block.graphics = Some(vec![graphic_from_path(
                command.args.first().map(String::as_str).unwrap_or(""),
                ctx,
            )]);
            blocks.push(block);
            i = command.end;
            continue;
        }
        if let Some(env) = match_env(body, i) {
            flush(&mut paragraph, paragraph_start, line, blocks, ctx);
            consume_env(
                &env,
                source_path,
                line,
                advance_line(body, i, env.end, line),
                blocks,
                ctx,
            );
            i = env.end;
            line = start_line + line_at(body, i).saturating_sub(1);
            paragraph_start = line;
            continue;
        }
        if starts_with(body, i, "\\[") || starts_with(body, i, "$$") {
            flush(&mut paragraph, paragraph_start, line, blocks, ctx);
            let display = read_display_math(body, i);
            if !display.starred {
                ctx.equation += 1;
            }
            let mut block = PrettyBlock::new(
                BlockKind::Math,
                source_path,
                line,
                line + advance_line(&display.tex, 0, display.tex.len(), 1) - 1,
            );
            block.inlines = Some(vec![PrettyInline::Math {
                tex: display.tex.clone(),
                display: Some(true),
            }]);
            if let Some(label) = display.label.clone() {
                block.id = format!("label-{label}");
                block.label = Some(label);
            }
            if !display.starred {
                block.number = Some(ctx.equation.to_string());
            }
            blocks.push(block);
            i = display.end;
            continue;
        }
        if at(body, i) == '\n' {
            let mut next = i;
            let mut breaks = 0;
            while next < body.len() {
                if at(body, next) == '\n' {
                    breaks += 1;
                    next = bump(body, next);
                    continue;
                }
                if matches!(at(body, next), ' ' | '\t' | '\r') {
                    next = bump(body, next);
                    continue;
                }
                if at(body, next) == '%' && prev(body, next) != '\\' {
                    while next < body.len() && at(body, next) != '\n' {
                        next = bump(body, next);
                    }
                    continue;
                }
                break;
            }
            if breaks >= 2 || next >= body.len() {
                flush(&mut paragraph, paragraph_start, line, blocks, ctx);
                i = next;
                line = start_line + line_at(body, i).saturating_sub(1);
                paragraph_start = line;
                continue;
            }
            paragraph.push(' ');
            i = bump(body, i);
            continue;
        }
        if paragraph.is_empty() {
            paragraph_start = line;
        }
        paragraph.push(at(body, i));
        i = bump(body, i);
        line = start_line + line_at(body, i).saturating_sub(1);
    }
    flush(&mut paragraph, paragraph_start, line, blocks, ctx);
}

struct EnvMatch {
    name: String,
    body: String,
    option: String,
    end: usize,
}

fn consume_env(
    env: &EnvMatch,
    source_path: &str,
    line: usize,
    end_line: usize,
    blocks: &mut Vec<PrettyBlock>,
    ctx: &mut ParseCtx,
) {
    if env.name == "abstract" {
        let mut block = PrettyBlock::new(BlockKind::Abstract, source_path, line, end_line);
        block.inlines = Some(parse_inlines(env.body.trim(), ctx));
        blocks.push(block);
        return;
    }
    if env.name == "thebibliography" {
        if !ctx.bib.is_empty() {
            blocks.push(bibliography_block(ctx, source_path, line));
        }
        return;
    }
    if quote_env(&env.name) {
        let mut block = PrettyBlock::new(BlockKind::Quote, source_path, line, line);
        block.inlines = Some(parse_inlines(env.body.trim(), ctx));
        blocks.push(block);
        return;
    }
    if code_env(&env.name) {
        let mut block = PrettyBlock::new(BlockKind::Code, source_path, line, line);
        block.inlines = Some(vec![PrettyInline::Text {
            text: env.body.trim_start_matches('\n').to_string(),
        }]);
        blocks.push(block);
        return;
    }
    if list_env(&env.name) {
        let items: Vec<Vec<PrettyInline>> = env
            .body
            .split("\\item")
            .skip(1)
            .map(|item| {
                parse_inlines(
                    Regex::new(r"^\s*\[[^\]]*\]")
                        .unwrap()
                        .replace(item, "")
                        .trim(),
                    ctx,
                )
            })
            .filter(|item| {
                !flatten_inlines(item).is_empty()
                    || item
                        .iter()
                        .any(|part| !matches!(part, PrettyInline::Text { .. }))
            })
            .collect();
        let mut block = PrettyBlock::new(BlockKind::List, source_path, line, line);
        block.inlines = Some(Vec::new());
        block.items = Some(items);
        block.level = Some(if env.name == "enumerate" || env.name == "inparaenum" {
            1
        } else {
            0
        });
        blocks.push(block);
        return;
    }
    if math_env(&env.name) {
        if !env.name.ends_with('*') {
            ctx.equation += 1;
        }
        let label = Regex::new(r"\\label\{([^}]+)\}")
            .unwrap()
            .captures(&env.body)
            .and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()));
        let tex = Regex::new(r"\\label\{[^}]+\}")
            .unwrap()
            .replace_all(&env.body, "")
            .trim()
            .to_string();
        let mut block = PrettyBlock::new(BlockKind::Math, source_path, line, line);
        block.inlines = Some(vec![PrettyInline::Math {
            tex,
            display: Some(true),
        }]);
        if let Some(label) = label {
            block.id = format!("label-{label}");
            block.label = Some(label);
        }
        if !env.name.ends_with('*') {
            block.number = Some(ctx.equation.to_string());
        }
        blocks.push(block);
        return;
    }
    if matches!(
        env.name.as_str(),
        "tabular" | "tabular*" | "tabularx" | "longtable" | "tabu"
    ) {
        let rows = parse_table(&strip_table_preamble(&env.body, &env.name), ctx);
        if !rows.is_empty() {
            let mut block = PrettyBlock::new(BlockKind::Table, source_path, line, line);
            block.inlines = Some(Vec::new());
            block.rows = Some(rows);
            blocks.push(block);
        }
        return;
    }
    if matches!(
        env.name.as_str(),
        "figure" | "figure*" | "wrapfigure" | "table" | "table*"
    ) {
        let table = env.name.starts_with("table");
        if table {
            ctx.table += 1;
        } else {
            ctx.figure += 1;
        }
        let caption = read_command_arg(&env.body, "caption");
        let label = Regex::new(r"\\label\{([^}]+)\}")
            .unwrap()
            .captures(&env.body)
            .and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()));
        let nested_name = if env.body.contains("\\begin{tabularx}") {
            "tabularx"
        } else if env.body.contains("\\begin{tabular*}") {
            "tabular*"
        } else {
            "tabular"
        };
        let nested = extract_env(&env.body, nested_name);
        let mut block = PrettyBlock::new(
            if table {
                BlockKind::Table
            } else {
                BlockKind::Figure
            },
            source_path,
            line,
            line,
        );
        block.inlines = Some(Vec::new());
        if let Some(label) = label.clone() {
            block.id = format!("label-{label}");
            block.label = Some(label);
        }
        block.caption = Some(parse_inlines(&caption, ctx));
        block.rows = nested.map(|body| parse_table(&strip_table_preamble(&body, nested_name), ctx));
        if !table {
            block.graphics = Some(collect_graphics(&env.body, ctx));
            block.sketch = Some(collect_tikz_sketch(&env.body));
        }
        block.number = Some(if table { ctx.table } else { ctx.figure }.to_string());
        blocks.push(block);
        return;
    }
    if ctx.theorems.contains_key(&env.name) || theorem_env(&env.name) {
        let def = ctx.theorems.get(&env.name).cloned().unwrap_or(TheoremDef {
            title: title_case(&env.name),
            counter: env.name.clone(),
        });
        let mut number = String::new();
        if env.name != "proof" {
            let next = ctx.theorem_counts.get(&def.counter).copied().unwrap_or(0) + 1;
            ctx.theorem_counts.insert(def.counter, next);
            number = next.to_string();
        }
        let label = Regex::new(r"\\label\{([^}]+)\}")
            .unwrap()
            .captures(&env.body)
            .and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()));
        let option = if env.option.is_empty() {
            String::new()
        } else {
            flatten_inlines(&parse_inlines(&env.option, ctx))
        };
        let lead = if env.name == "proof" {
            if option.is_empty() {
                "Proof.".into()
            } else {
                format!("Proof ({option}).")
            }
        } else {
            format!(
                "{}{}{}.",
                def.title,
                if number.is_empty() {
                    String::new()
                } else {
                    format!(" {number}")
                },
                if option.is_empty() {
                    String::new()
                } else {
                    format!(" ({option})")
                }
            )
        };
        let inner = Regex::new(r"\\label\{[^}]+\}")
            .unwrap()
            .replace_all(&env.body, "")
            .trim()
            .to_string();
        if Regex::new(r"\\begin\{|\\\[|\\section|\\subsection|\\includegraphics")
            .unwrap()
            .is_match(&inner)
        {
            let mut block = PrettyBlock::new(BlockKind::Theorem, source_path, line, line);
            block.inlines = Some(Vec::new());
            if let Some(label) = label.clone() {
                block.id = format!("label-{label}");
                block.label = Some(label);
            }
            block.number = Some(number);
            block.lead = Some(lead);
            blocks.push(block);
            parse_body(&inner, source_path, line, blocks, ctx);
            return;
        }
        let mut block = PrettyBlock::new(BlockKind::Theorem, source_path, line, line);
        block.inlines = Some(parse_inlines(&inner, ctx));
        if let Some(label) = label {
            block.id = format!("label-{label}");
            block.label = Some(label);
        }
        block.number = Some(number);
        block.lead = Some(lead);
        blocks.push(block);
        return;
    }
    parse_body(&env.body, source_path, line, blocks, ctx);
}

fn parse_inlines(source: &str, ctx: &mut ParseCtx) -> Vec<PrettyInline> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut text = String::new();
    let push_text = |text: &mut String, out: &mut Vec<PrettyInline>| {
        if !text.is_empty() {
            out.push(PrettyInline::Text {
                text: decode_text(text),
            });
            text.clear();
        }
    };
    while i < source.len() {
        if at(source, i) == '%' && prev(source, i) != '\\' {
            while i < source.len() && at(source, i) != '\n' {
                i = bump(source, i);
            }
            continue;
        }
        if at(source, i) == '{' {
            let (value, end) = read_group(source, i);
            push_text(&mut text, &mut out);
            out.extend(parse_inlines(&value, ctx));
            i = end;
            continue;
        }
        if starts_with(source, i, "$$") {
            push_text(&mut text, &mut out);
            let end = source[i + 2..].find("$$").map(|n| i + 2 + n);
            out.push(PrettyInline::Math {
                tex: source[i + 2..end.unwrap_or(source.len())]
                    .trim()
                    .to_string(),
                display: Some(true),
            });
            i = end.map(|n| n + 2).unwrap_or(source.len());
            continue;
        }
        if at(source, i) == '$' {
            push_text(&mut text, &mut out);
            let end = find_unescaped(source, '$', i + 1);
            out.push(PrettyInline::Math {
                tex: source[i + 1..end.unwrap_or(source.len())]
                    .trim()
                    .to_string(),
                display: None,
            });
            i = end.map(|n| n + 1).unwrap_or(source.len());
            continue;
        }
        if starts_with(source, i, "\\(") || starts_with(source, i, "\\[") {
            push_text(&mut text, &mut out);
            let display = at(source, i + 1) == '[';
            let close = if display { "\\]" } else { "\\)" };
            let end = source[i + 2..].find(close).map(|n| i + 2 + n);
            out.push(PrettyInline::Math {
                tex: source[i + 2..end.unwrap_or(source.len())]
                    .trim()
                    .to_string(),
                display: Some(display),
            });
            i = end.map(|n| n + 2).unwrap_or(source.len());
            continue;
        }
        if starts_with(source, i, "\\\\") {
            push_text(&mut text, &mut out);
            out.push(PrettyInline::Break);
            i += 2;
            if at(source, i) == '[' {
                i = read_bracket(source, i).1;
            }
            continue;
        }
        if at(source, i) == '~' {
            text.push(' ');
            i += 1;
            continue;
        }
        if starts_with(source, i, "\\verb") && !is_letter(at(source, i + 5)) {
            let starred = at(source, i + 5) == '*';
            let delim = if starred {
                at(source, i + 6)
            } else {
                at(source, i + 5)
            };
            let start = if starred { i + 7 } else { i + 6 };
            let end = if delim == '\0' {
                None
            } else {
                source[start..].find(delim).map(|n| start + n)
            };
            push_text(&mut text, &mut out);
            out.push(PrettyInline::Style {
                style: InlineStyle::Code,
                children: vec![PrettyInline::Text {
                    text: source[start..end.unwrap_or(source.len())].to_string(),
                }],
            });
            i = end.map(|n| n + delim.len_utf8()).unwrap_or(source.len());
            continue;
        }
        if at(source, i) == '\\' && at(source, i + 1) != '\0' && !is_letter(at(source, i + 1)) {
            if let Some((value, end)) = read_accent(source, i) {
                text.push_str(&value);
                i = end;
                continue;
            }
            if ",;:!".contains(at(source, i + 1)) {
                text.push(' ');
                i += 2;
                continue;
            }
            if let Some(symbol) = symbol(&at(source, i + 1).to_string()) {
                text.push_str(symbol);
                i += 2;
                continue;
            }
        }
        if at(source, i) == '\\' && is_letter(at(source, i + 1)) {
            let (name, named_end) = read_command_name(source, i);
            if let Some(style) = decl_command(&name) {
                let mut next = named_end;
                while at(source, next) == ' ' {
                    next = bump(source, next);
                }
                if at(source, next) != '{' {
                    push_text(&mut text, &mut out);
                    out.push(PrettyInline::Style {
                        style: parse_style(style),
                        children: parse_inlines(&source[named_end..], ctx),
                    });
                    break;
                }
            }
            let command = read_raw_command(source, i, command_arity(&name));
            push_text(&mut text, &mut out);
            if let Some(style) =
                style_command(&command.name).or_else(|| decl_command(&command.name))
            {
                out.push(PrettyInline::Style {
                    style: parse_style(style),
                    children: parse_inlines(
                        command.args.first().map(String::as_str).unwrap_or(""),
                        ctx,
                    ),
                });
            } else if cite_command(&command.name) {
                let keys: Vec<String> = command
                    .args
                    .first()
                    .cloned()
                    .unwrap_or_default()
                    .split(',')
                    .map(|item| item.trim().to_string())
                    .filter(|item| !item.is_empty())
                    .collect();
                let resolved: Vec<String> = keys
                    .iter()
                    .map(|key| ctx.cites.get(key).cloned().unwrap_or_else(|| key.clone()))
                    .collect();
                let note = command
                    .optionals
                    .first()
                    .map(|value| format!(", {}", flatten_inlines(&parse_inlines(value, ctx))))
                    .unwrap_or_default();
                out.push(PrettyInline::Cite {
                    text: format!("[{}{}]", resolved.join(", "), note),
                    keys,
                    command: Some(command.name.clone()),
                    optional: command.optionals.first().cloned(),
                });
            } else if ref_command(&command.name) {
                let keys: Vec<String> = command
                    .args
                    .first()
                    .cloned()
                    .unwrap_or_default()
                    .split(',')
                    .map(|item| item.trim().to_string())
                    .filter(|item| !item.is_empty())
                    .collect();
                let parts: Vec<String> = keys
                    .iter()
                    .map(|key| format_ref(&command.name, key, ctx))
                    .collect();
                out.push(PrettyInline::Ref {
                    text: parts.join(", "),
                    target: keys.first().cloned().unwrap_or_default(),
                    command: Some(command.name.clone()),
                });
            } else if command.name == "href" && command.args.get(1).is_some() {
                let href = safe_href(command.args.first().map(String::as_str).unwrap_or(""));
                let children =
                    parse_inlines(command.args.get(1).map(String::as_str).unwrap_or(""), ctx);
                if let Some(href) = href {
                    out.push(PrettyInline::Link { href, children });
                } else {
                    out.extend(children);
                }
            } else if command.name == "hyperref" && !command.args.is_empty() {
                let target = command.args.first().cloned().unwrap_or_default();
                let children = if let Some(label) = command.args.get(1) {
                    parse_inlines(label, ctx)
                } else {
                    vec![PrettyInline::Text {
                        text: format_ref("autoref", &target, ctx),
                    }]
                };
                out.push(PrettyInline::Link {
                    href: format!("#label-{target}"),
                    children,
                });
            } else if (command.name == "url" || command.name == "nolinkurl")
                && !command.args.is_empty()
            {
                let raw = command.args.first().cloned().unwrap_or_default();
                let href = if raw.starts_with("http") || raw.starts_with("mailto:") {
                    raw.clone()
                } else {
                    format!("https://{raw}")
                };
                let children = vec![PrettyInline::Text { text: raw }];
                if let Some(href) = safe_href(&href) {
                    out.push(PrettyInline::Link { href, children });
                } else {
                    out.extend(children);
                }
            } else if command.name == "footnote" || command.name == "thanks" {
                let n = ctx.footnotes.len() + 1;
                let inlines =
                    parse_inlines(command.args.first().map(String::as_str).unwrap_or(""), ctx);
                ctx.footnotes.push(PrettyFootnote { n, inlines });
                out.push(PrettyInline::Footnote { n });
            } else if (command.name == "textcolor" || command.name == "colorbox")
                && command.args.get(1).is_some()
            {
                out.extend(parse_inlines(
                    command.args.get(1).map(String::as_str).unwrap_or(""),
                    ctx,
                ));
            } else if (command.name == "multirow" || command.name == "multicolumn")
                && !command.args.is_empty()
            {
                out.extend(parse_inlines(
                    command.args.last().map(String::as_str).unwrap_or(""),
                    ctx,
                ));
            } else if command.name == "includegraphics" {
                out.push(PrettyInline::Text {
                    text: command
                        .args
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "figure".into()),
                });
            } else if let Some(symbol) = symbol(&command.name) {
                out.push(PrettyInline::Text {
                    text: symbol.to_string(),
                });
            } else if drop_command(&command.name)
                || command.name == "maketitle"
                || command.name.contains('@')
            {
            } else if !command.args.is_empty() {
                out.extend(parse_inlines(
                    command.args.last().map(String::as_str).unwrap_or(""),
                    ctx,
                ));
            }
            i = command.end;
            continue;
        }
        if at(source, i) == '}' {
            i += 1;
            continue;
        }
        text.push(at(source, i));
        i = bump(source, i);
    }
    push_text(&mut text, &mut out);
    collapse_breaks(merge_text(out))
}

fn parse_style(style: &str) -> InlineStyle {
    match style {
        "bold" => InlineStyle::Bold,
        "code" => InlineStyle::Code,
        "underline" => InlineStyle::Underline,
        "smallcaps" => InlineStyle::Smallcaps,
        _ => InlineStyle::Emph,
    }
}

fn format_ref(command: &str, key: &str, ctx: &ParseCtx) -> String {
    let Some(info) = ctx.labels.get(key) else {
        return key.to_string();
    };
    match command {
        "eqref" => format!("({})", info.text),
        "autoref" | "cref" | "Cref" | "vref" | "Vref" => format!("{} {}", info.kind, info.text),
        _ => info.text.clone(),
    }
}

fn strip_table_preamble(source: &str, name: &str) -> String {
    let mut i = 0;
    while matches!(at(source, i), ' ' | '\n') {
        i = bump(source, i);
    }
    if name == "tabular*" || name == "tabularx" {
        if at(source, i) == '{' {
            i = read_group(source, i).1;
        }
        while matches!(at(source, i), ' ' | '\n') {
            i = bump(source, i);
        }
    }
    if at(source, i) == '[' {
        i = read_bracket(source, i).1;
    }
    while matches!(at(source, i), ' ' | '\n') {
        i = bump(source, i);
    }
    if at(source, i) == '{' {
        i = read_group(source, i).1;
    }
    source[i..].to_string()
}

fn strip_comments(source: &str) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < source.len() {
        if at(source, i) == '%' && prev(source, i) != '\\' {
            while i < source.len() && at(source, i) != '\n' {
                i = bump(source, i);
            }
            out.push('\n');
            continue;
        }
        out.push(at(source, i));
        i = bump(source, i);
    }
    out
}

fn parse_table(source: &str, ctx: &mut ParseCtx) -> Vec<Vec<Vec<PrettyInline>>> {
    let cleaned = strip_comments(source);
    let cleaned = Regex::new(
        r"\\(?:toprule|midrule|bottomrule|hline|cline\{[^}]*\}|cmidrule(?:\([^)]*\))?\{[^}]*\})",
    )
    .unwrap()
    .replace_all(&cleaned, "");
    let cleaned =
        Regex::new(r"\\(?:rule|specialrule)(?:\[[^\]]*\])?\{[^}]*\}\{[^}]*\}(?:\{[^}]*\})?")
            .unwrap()
            .replace_all(&cleaned, "");
    let cleaned = Regex::new(
        r"\\multirow(?:\[[^\]]*\])?\{[^}]*\}(?:\{[^}]*\}|\*)\{([^{}]*(?:\{[^{}]*\}[^{}]*)*)\}",
    )
    .unwrap()
    .replace_all(&cleaned, "$1");
    let cleaned = Regex::new(r"\\multicolumn\{\d+\}\{[^}]*\}\{([^{}]*(?:\{[^{}]*\}[^{}]*)*)\}")
        .unwrap()
        .replace_all(&cleaned, "$1");
    let cleaned = Regex::new(r"\\(?:centering|small|footnotesize|scriptsize)\b")
        .unwrap()
        .replace_all(&cleaned, "");
    let cleaned = cleaned.replace("\\&", "\u{0000}");
    cleaned
        .split("\\\\")
        .map(|row| row.trim().to_string())
        .filter(|row| {
            !row.is_empty()
                && !Regex::new(r"^\{?[lcr|@{}pbm]+\}?$")
                    .unwrap()
                    .is_match(&row.split_whitespace().collect::<String>())
        })
        .map(|row| {
            row.split('&')
                .map(|cell| parse_inlines(cell.replace('\u{0000}', "&").trim(), ctx))
                .collect()
        })
        .filter(|row: &Vec<Vec<PrettyInline>>| {
            row.iter().any(|cell| !flatten_inlines(cell).is_empty())
        })
        .collect()
}

fn collect_graphics(source: &str, ctx: &ParseCtx) -> Vec<PrettyGraphic> {
    let mut graphics = Vec::new();
    let mut i = 0;
    while i < source.len() {
        let Some(rel) = source[i..].find("\\includegraphics") else {
            break;
        };
        let at = i + rel;
        let command = read_raw_command(source, at, 1);
        graphics.push(graphic_from_path(
            command.args.first().map(String::as_str).unwrap_or(""),
            ctx,
        ));
        i = command.end;
    }
    graphics
}

fn graphic_from_path(spec: &str, ctx: &ParseCtx) -> PrettyGraphic {
    let resolved = resolve_graphic_path(spec, &ctx.assets, &ctx.graphic_dirs)
        .unwrap_or_else(|| spec.to_string());
    let lower = resolved.to_ascii_lowercase();
    let kind = if lower.ends_with(".pdf") {
        GraphicKind::Pdf
    } else if lower.ends_with(".eps") {
        GraphicKind::Eps
    } else if !ctx.assets.is_empty()
        && resolve_graphic_path(spec, &ctx.assets, &ctx.graphic_dirs).is_none()
    {
        GraphicKind::Missing
    } else {
        GraphicKind::Image
    };
    PrettyGraphic {
        path: resolved,
        kind,
    }
}

fn collect_tikz_sketch(source: &str) -> Vec<String> {
    if !Regex::new(r"\\begin\{tikzpicture\}|\\tikz\b")
        .unwrap()
        .is_match(source)
    {
        return Vec::new();
    }
    let mut ctx = ParseCtx {
        labels: HashMap::new(),
        cites: HashMap::new(),
        bib: Vec::new(),
        theorems: HashMap::new(),
        theorem_counts: HashMap::new(),
        section: [0, 0, 0, 0],
        figure: 0,
        table: 0,
        equation: 0,
        footnotes: Vec::new(),
        assets: Vec::new(),
        graphic_dirs: vec![String::new()],
    };
    let mut labels = Vec::new();
    for caps in Regex::new(r"\\node(?:\[[^\]]*\])?[^{]*\{([^{}]*(?:\{[^{}]*\}[^{}]*)*)\}")
        .unwrap()
        .captures_iter(source)
    {
        let text = flatten_inlines(&parse_inlines(
            caps.get(1).map(|m| m.as_str()).unwrap_or(""),
            &mut ctx,
        ));
        if !text.is_empty() && !labels.contains(&text) {
            labels.push(text);
        }
    }
    labels.into_iter().take(24).collect()
}

struct Heading {
    level: u8,
    title: String,
    end: usize,
}

fn match_heading(source: &str, index: usize) -> Option<Heading> {
    if at(source, index) != '\\' {
        return None;
    }
    let command = read_raw_command(source, index, 1);
    let level = match command.name.as_str() {
        "part" | "chapter" | "section" => 1,
        "subsection" => 2,
        "subsubsection" => 3,
        "paragraph" | "subparagraph" => 4,
        _ => return None,
    };
    let title = command.args.first()?.clone();
    if title.is_empty() {
        return None;
    }
    Some(Heading {
        level,
        title,
        end: command.end,
    })
}

fn match_env(source: &str, index: usize) -> Option<EnvMatch> {
    if !starts_with(source, index, "\\begin{") {
        return None;
    }
    let close = source[index + 7..].find('}').map(|n| index + 7 + n)?;
    let name = source[index + 7..close].to_string();
    if !name.chars().all(|ch| ch.is_ascii_alphabetic() || ch == '*') {
        return None;
    }
    let mut open = close + 1;
    let mut option = String::new();
    while at(source, open) == ' ' {
        open = bump(source, open);
    }
    if at(source, open) == '[' {
        let group = read_bracket(source, open);
        option = group.0;
        open = group.1;
    }
    let token_begin = format!("\\begin{{{name}}}");
    let token_end = format!("\\end{{{name}}}");
    let mut depth = 1;
    let mut i = open;
    while i < source.len() {
        if starts_with(source, i, &token_begin) {
            depth += 1;
            i += token_begin.len();
            continue;
        }
        if starts_with(source, i, &token_end) {
            depth -= 1;
            if depth == 0 {
                return Some(EnvMatch {
                    name,
                    body: source[open..i].to_string(),
                    option,
                    end: i + token_end.len(),
                });
            }
            i += token_end.len();
            continue;
        }
        i = bump(source, i);
    }
    Some(EnvMatch {
        name,
        body: source[open..].to_string(),
        option,
        end: source.len(),
    })
}

struct DisplayMath {
    tex: String,
    end: usize,
    label: Option<String>,
    starred: bool,
}

fn read_display_math(source: &str, index: usize) -> DisplayMath {
    if starts_with(source, index, "$$") {
        let end = source[index + 2..].find("$$").map(|n| index + 2 + n);
        let tex = source[index + 2..end.unwrap_or(source.len())].to_string();
        let label = Regex::new(r"\\label\{([^}]+)\}")
            .unwrap()
            .captures(&tex)
            .and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()));
        return DisplayMath {
            tex: Regex::new(r"\\label\{[^}]+\}")
                .unwrap()
                .replace_all(&tex, "")
                .trim()
                .to_string(),
            end: end.map(|n| n + 2).unwrap_or(source.len()),
            label,
            starred: true,
        };
    }
    let end = source[index + 2..].find("\\]").map(|n| index + 2 + n);
    let tex = source[index + 2..end.unwrap_or(source.len())].to_string();
    let label = Regex::new(r"\\label\{([^}]+)\}")
        .unwrap()
        .captures(&tex)
        .and_then(|caps| caps.get(1).map(|m| m.as_str().to_string()));
    DisplayMath {
        tex: Regex::new(r"\\label\{[^}]+\}")
            .unwrap()
            .replace_all(&tex, "")
            .trim()
            .to_string(),
        end: end.map(|n| n + 2).unwrap_or(source.len()),
        label,
        starred: true,
    }
}

fn decode_text(value: &str) -> String {
    let mut next = Regex::new(r"\\([%&#_$])")
        .unwrap()
        .replace_all(value, "$1")
        .into_owned();
    next = next
        .replace("\\ ", " ")
        .replace("---", "—")
        .replace("--", "–")
        .replace("``", "“")
        .replace("''", "”")
        .replace('`', "‘");
    let mut collapsed = String::new();
    let mut prev_space = false;
    for ch in next.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                collapsed.push(' ');
            }
            prev_space = true;
        } else {
            collapsed.push(ch);
            prev_space = false;
        }
    }
    collapsed
}

fn collapse_breaks(inlines: Vec<PrettyInline>) -> Vec<PrettyInline> {
    let mut out = Vec::new();
    for item in inlines {
        if let PrettyInline::Text { text } = &item {
            if text.trim().is_empty()
                && (out.is_empty() || matches!(out.last(), Some(PrettyInline::Break)))
            {
                continue;
            }
        }
        if matches!(item, PrettyInline::Break)
            && (out.is_empty() || matches!(out.last(), Some(PrettyInline::Break)))
        {
            continue;
        }
        out.push(item);
    }
    while matches!(out.first(), Some(PrettyInline::Break)) {
        out.remove(0);
    }
    while matches!(out.last(), Some(PrettyInline::Break)) {
        out.pop();
    }
    out
}

fn merge_text(inlines: Vec<PrettyInline>) -> Vec<PrettyInline> {
    let mut out: Vec<PrettyInline> = Vec::new();
    for item in inlines {
        if let (PrettyInline::Text { text }, Some(PrettyInline::Text { text: prev })) =
            (&item, out.last_mut())
        {
            prev.push_str(text);
        } else {
            out.push(item);
        }
    }
    out
}

fn read_accent(source: &str, start: usize) -> Option<(String, usize)> {
    let mark = at(source, start + 1).to_string();
    if !matches!(
        mark.as_str(),
        "'" | "`" | "^" | "\"" | "~" | "=" | "." | "v" | "u" | "H" | "c" | "k" | "r"
    ) {
        return None;
    }
    let i = start + 1 + mark.len();
    if at(source, i) == '{' {
        let (value, end) = read_group(source, i);
        let letter = value.trim_start_matches('\\');
        return Some((
            accent(&mark, letter).unwrap_or_else(|| letter.to_string()),
            end,
        ));
    }
    if at(source, i) == '\\' {
        let command = read_raw_command(source, i, 0);
        let letter = if command.name == "i" {
            "i"
        } else {
            command.name.as_str()
        };
        return Some((
            accent(&mark, letter).unwrap_or_else(|| letter.to_string()),
            command.end,
        ));
    }
    let letter = at(source, i).to_string();
    Some((accent(&mark, &letter).unwrap_or(letter), bump(source, i)))
}

fn read_following_label(source: &str, index: usize) -> Option<(String, usize)> {
    let mut i = index;
    while matches!(at(source, i), ' ' | '\n') {
        i = bump(source, i);
    }
    if !starts_with(source, i, "\\label") {
        return None;
    }
    let command = read_raw_command(source, i, 1);
    command.args.first().cloned().map(|key| (key, command.end))
}

fn bump_section(ctx: &mut ParseCtx, level: u8) {
    let idx = level.saturating_sub(1) as usize;
    if idx < ctx.section.len() {
        ctx.section[idx] += 1;
        for n in idx + 1..ctx.section.len() {
            ctx.section[n] = 0;
        }
    }
}

#[allow(dead_code)]
fn _keep_plain(block: &PrettyBlock) -> String {
    block_plain_text(block)
}
