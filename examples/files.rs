use heron_tex::{parse_pretty_document, PrettySource};

fn main() {
    let source = r#"\documentclass{article}
\title{Hello}
\begin{document}
\maketitle
\section{Intro}
A readable draft.
\end{document}
"#;
    let doc = parse_pretty_document(
        "main.tex",
        &[PrettySource {
            path: "main.tex".into(),
            content: source.into(),
        }],
        &[],
    );
    println!("{}", doc.title);
}
