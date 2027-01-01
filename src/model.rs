use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrettySource {
    pub path: String,
    pub content: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PrettyInline {
    Text {
        text: String,
    },
    Style {
        style: InlineStyle,
        children: Vec<PrettyInline>,
    },
    Cite {
        text: String,
        keys: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        command: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        optional: Option<String>,
    },
    Ref {
        text: String,
        target: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        command: Option<String>,
    },
    Link {
        href: String,
        children: Vec<PrettyInline>,
    },
    Math {
        tex: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        display: Option<bool>,
    },
    Footnote {
        n: usize,
    },
    Break,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InlineStyle {
    Emph,
    Bold,
    Code,
    Underline,
    Smallcaps,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrettyGraphic {
    pub path: String,
    pub kind: GraphicKind,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum GraphicKind {
    Image,
    Pdf,
    Eps,
    Missing,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BibEntry {
    pub key: String,
    pub number: String,
    pub inlines: Vec<PrettyInline>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PrettyBlock {
    pub id: String,
    pub kind: BlockKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inlines: Option<Vec<PrettyInline>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<Vec<PrettyInline>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<Vec<PrettyInline>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows: Option<Vec<Vec<Vec<PrettyInline>>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graphics: Option<Vec<PrettyGraphic>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sketch: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entries: Option<Vec<BibEntry>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_tex: Option<String>,
    pub source_path: String,
    pub line_start: usize,
    pub line_end: usize,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BlockKind {
    Title,
    Author,
    Date,
    Abstract,
    Heading,
    Paragraph,
    Math,
    List,
    Quote,
    Figure,
    Table,
    Code,
    Theorem,
    Bibliography,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrettyFootnote {
    pub n: usize,
    pub inlines: Vec<PrettyInline>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OutlineItem {
    pub id: String,
    pub level: u8,
    pub title: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrettyDocument {
    pub title: String,
    pub author: String,
    pub date: String,
    pub columns: u8,
    pub blocks: Vec<PrettyBlock>,
    pub footnotes: Vec<PrettyFootnote>,
    pub outline: Vec<OutlineItem>,
}

#[derive(Clone, Debug)]
pub struct SourceOrigin {
    pub path: String,
    pub line: usize,
}

impl PrettyBlock {
    pub fn new(
        kind: BlockKind,
        source_path: impl Into<String>,
        line_start: usize,
        line_end: usize,
    ) -> Self {
        let source_path = source_path.into();
        Self {
            id: format!("{:?}-{source_path}-{line_start}-{line_end}", kind).to_lowercase(),
            kind,
            level: None,
            inlines: None,
            items: None,
            caption: None,
            rows: None,
            graphics: None,
            sketch: None,
            entries: None,
            label: None,
            number: None,
            lead: None,
            raw_tex: None,
            source_path,
            line_start,
            line_end,
        }
    }
}

pub fn flatten_inlines(inlines: &[PrettyInline]) -> String {
    let mut out = String::new();
    for item in inlines {
        match item {
            PrettyInline::Text { text }
            | PrettyInline::Cite { text, .. }
            | PrettyInline::Ref { text, .. } => out.push_str(text),
            PrettyInline::Style { children, .. } | PrettyInline::Link { children, .. } => {
                out.push_str(&flatten_inlines(children))
            }
            PrettyInline::Math { tex, .. } => out.push_str(tex),
            PrettyInline::Footnote { n } => out.push_str(&n.to_string()),
            PrettyInline::Break => out.push(' '),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn block_plain_text(block: &PrettyBlock) -> String {
    if let Some(items) = &block.items {
        return items
            .iter()
            .map(|item| flatten_inlines(item))
            .collect::<Vec<_>>()
            .join(" ");
    }
    if let Some(rows) = &block.rows {
        return rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| flatten_inlines(cell))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join(" ");
    }
    if let Some(entries) = &block.entries {
        return entries
            .iter()
            .map(|item| flatten_inlines(&item.inlines))
            .collect::<Vec<_>>()
            .join(" ");
    }
    let mut parts = Vec::new();
    if let Some(lead) = &block.lead {
        if !lead.is_empty() {
            parts.push(lead.clone());
        }
    }
    if let Some(inlines) = &block.inlines {
        let text = flatten_inlines(inlines);
        if !text.is_empty() {
            parts.push(text);
        }
    }
    if let Some(caption) = &block.caption {
        let text = flatten_inlines(caption);
        if !text.is_empty() {
            parts.push(text);
        }
    }
    if let Some(sketch) = &block.sketch {
        if !sketch.is_empty() {
            parts.push(sketch.join(" "));
        }
    }
    parts.join(" ")
}
