use heron_tex::{
    block_plain_text, compile_store, flatten_inlines, parse_pretty_document, BlockKind,
    MemoryStore, PrettyInline, PrettySource, ProjectStore,
};

const ARTICLE: &str = r#"\documentclass{article}
\title{Heron fixture article}
\author{Heron tests}
\begin{document}
\maketitle
\begin{abstract}
A short synthetic paper used to verify import, compile, and annotation.
\end{abstract}
\section{Introduction}
An untrusted agent proposes typed operations before execution.
The workspace keeps the paper as the source of truth.

\begin{equation}
E = mc^2
\end{equation}

See \cite{heron} and \textbf{the compiled page}.
\input{extra}
\end{document}
"#;

#[test]
fn compiles_splash_demo() {
    let doc = parse_pretty_document(
        "main.tex",
        &[
            PrettySource {
                path: "main.tex".into(),
                content: r#"\documentclass{article}
\newcommand{\RR}{\mathbb{R}}
\title{A readable TeX draft}
\author{Heron compiler}
\begin{document}
\maketitle
\begin{abstract}
A custom TeX compiler turns source into a paper you can read immediately.
\end{abstract}
\section{Compile the draft}
The engine expands included files, macros such as $\RR^n$, and citations like \cite{knuth}.

\input{note}

\begin{equation}
E = mc^2
\end{equation}

\begin{center}
\begin{tabular}{ll}
Capability & Draft \\
\hline
Macros & expanded \\
Includes & expanded \\
Math & rendered \\
\end{tabular}
\end{center}

\begin{thebibliography}{9}
\bibitem{knuth} Donald Knuth. The TeXbook. 1984.
\end{thebibliography}
\end{document}
"#
                .into(),
            },
            PrettySource {
                path: "note.tex".into(),
                content: "Included files stay part of the same compile.\n".into(),
            },
        ],
        &[],
    );
    assert_eq!(doc.title, "A readable TeX draft");
    let prose = doc
        .blocks
        .iter()
        .map(block_plain_text)
        .collect::<Vec<_>>()
        .join(" ");
    assert!(prose.contains("Included files stay part of the same compile"));
    assert!(prose.contains("[1]"));
    assert!(doc.blocks.iter().any(|item| item.kind == BlockKind::Math
        && flatten_inlines(item.inlines.as_deref().unwrap_or(&[])).contains("E = mc^2")));
    assert!(doc.blocks.iter().any(|item| item.kind == BlockKind::Table));
    assert!(!prose.contains("begin{center}"));
}

#[test]
fn reads_title_abstract_sections_math_and_citations() {
    let doc = parse_pretty_document(
        "main.tex",
        &[
            PrettySource {
                path: "main.tex".into(),
                content: ARTICLE.into(),
            },
            PrettySource {
                path: "extra.tex".into(),
                content: "Included appendix note.\n".into(),
            },
        ],
        &[],
    );
    assert_eq!(doc.title, "Heron fixture article");
    assert!(doc.outline.iter().any(|item| item.title == "Introduction"));
    assert!(doc
        .blocks
        .iter()
        .any(|item| item.kind == BlockKind::Abstract));
    let prose = doc
        .blocks
        .iter()
        .map(block_plain_text)
        .collect::<Vec<_>>()
        .join(" ");
    assert!(prose.contains("source of truth"));
    assert!(prose.contains("Included appendix note"));
    assert!(prose.contains("the compiled page"));
}

#[test]
fn resolves_citations_figures_tables_and_macros() {
    let doc = parse_pretty_document(
        "main.tex",
        &[PrettySource {
            path: "main.tex".into(),
            content: r#"\documentclass{article}
\newcommand{\RR}{\mathbb R}
\newcommand{\doi}[1]{\href{https://doi.org/#1}{doi:#1}}
\newtheorem{theorem}{Theorem}
\title{Resolved paper}
\begin{document}
\maketitle
\section{Introduction}\label{sec:intro}
See \cite{heron} and Figure~\ref{fig:main} in Section~\ref{sec:intro}.
Visit \url{https://heronresearch.dev} or \href{https://arxiv.org/abs/1706.03762}{the paper}.
The field is $\RR$. A note\footnote{Kept as a footnote.}.
\begin{theorem}[Main]\label{thm:main}
The compiled page stays readable.
\end{theorem}
\begin{figure}
\includegraphics{figures/plot}
\caption{A plotted curve.}\label{fig:main}
\end{figure}
\begin{table}
\caption{Counts}\label{tab:counts}
\begin{tabular}{lr}
Name & Value\\
Alpha & 1\\
\end{tabular}
\end{table}
\begin{thebibliography}{9}
\bibitem{heron} Ada Lovelace. \href{https://example.com/heron}{Heron notes}. 2026.
\end{thebibliography}
\end{document}"#
                .into(),
        }],
        &["figures/plot.png".into()],
    );
    let prose = doc
        .blocks
        .iter()
        .map(block_plain_text)
        .collect::<Vec<_>>()
        .join(" ");
    assert!(prose.contains("[1]"));
    assert!(prose.contains("Figure 1"));
    assert!(doc.blocks.iter().any(|item| item.kind == BlockKind::Figure
        && item
            .graphics
            .as_ref()
            .and_then(|g| g.first())
            .map(|g| g.path.as_str())
            == Some("figures/plot.png")));
    assert!(doc
        .blocks
        .iter()
        .any(|item| item.kind == BlockKind::Bibliography
            && item
                .entries
                .as_ref()
                .and_then(|e| e.first())
                .map(|e| e.key.as_str())
                == Some("heron")));
    let cite = doc
        .blocks
        .iter()
        .flat_map(|item| item.inlines.clone().unwrap_or_default())
        .find(|item| matches!(item, PrettyInline::Cite { .. }));
    match cite {
        Some(PrettyInline::Cite { keys, .. }) => assert_eq!(keys, vec!["heron".to_string()]),
        _ => panic!("missing cite"),
    }
}

#[test]
fn keeps_source_line_numbers_and_include_origins() {
    let doc = parse_pretty_document(
        "main.tex",
        &[
            PrettySource {
                path: "main.tex".into(),
                content: ARTICLE.into(),
            },
            PrettySource {
                path: "extra.tex".into(),
                content: "Included appendix note.\n".into(),
            },
        ],
        &[],
    );
    let heading = doc
        .blocks
        .iter()
        .find(|item| item.kind == BlockKind::Heading)
        .expect("heading");
    assert_eq!(heading.line_start, 9);
    assert_eq!(heading.source_path, "main.tex");
    let included = parse_pretty_document(
        "main.tex",
        &[
            PrettySource {
                path: "main.tex".into(),
                content:
                    "\\documentclass{article}\n\\begin{document}\n\\input{extra}\n\\end{document}\n"
                        .into(),
            },
            PrettySource {
                path: "extra.tex".into(),
                content: "Included note for editing.\n".into(),
            },
        ],
        &[],
    );
    let paragraph = included
        .blocks
        .iter()
        .find(|item| item.kind == BlockKind::Paragraph)
        .expect("included paragraph");
    assert_eq!(paragraph.source_path, "extra.tex");
    assert_eq!(paragraph.line_start, 1);
}

#[test]
fn compiles_from_memory_store_as_s3_stand_in() {
    let mut store = MemoryStore::new();
    store.insert("papers/demo/main.tex", ARTICLE.as_bytes().to_vec());
    store.insert(
        "papers/demo/extra.tex",
        b"Included appendix note.\n".to_vec(),
    );
    let mut project = MemoryStore::new();
    project.insert(
        "main.tex",
        store.read_bytes("papers/demo/main.tex").unwrap(),
    );
    project.insert(
        "extra.tex",
        store.read_bytes("papers/demo/extra.tex").unwrap(),
    );
    let doc = compile_store(&project, "main.tex").unwrap();
    assert_eq!(doc.title, "Heron fixture article");
}
