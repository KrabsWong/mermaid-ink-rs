# Git Graph

- **Header**: `gitGraph`
- **Common Use Case**: Branching, merging & release flows
- **Vector SVG**: [Light SVG](svg/gitgraph-light.svg) · [Dark SVG](svg/gitgraph-dark.svg)

## Light Theme Preview (2x Retina)

![Git Graph Light](img/gitgraph-light.png)

## Dark Theme Preview (2x Retina)

![Git Graph Dark](img/gitgraph-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"gitGraph
    commit id: "init" tag: "v0.1.0"
    branch feat/elk-slim
    checkout feat/elk-slim
    commit id: "direct-elk"
    commit id: "trim-regex" type: HIGHLIGHT
    checkout main
    merge feat/elk-slim id: "merge-slim" tag: "v0.1.2"
    branch feat/charts
    checkout feat/charts
    commit id: "pie-quad"
    commit id: "gantt-mindmap"
    checkout main
    commit id: "hotfix-escape" type: REVERSE
    merge feat/charts id: "release-prep" tag: "v0.2.0""#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("gitgraph-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
