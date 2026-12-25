# Timeline

- **Header**: `timeline`
- **Common Use Case**: Chronological milestones & product evolution
- **Vector SVG**: [Light SVG](svg/timeline-light.svg) · [Dark SVG](svg/timeline-dark.svg)

## Light Theme Preview (2x Retina)

![Timeline Light](img/timeline-light.png)

## Dark Theme Preview (2x Retina)

![Timeline Dark](img/timeline-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"timeline
    title mermaid-ink-rs Release Milestones
    section Core Foundation
        v0.1.0 : Ported 6 core diagram families : Built-in 17 light & dark themes
        v0.1.1 : Rounded orthogonal routing & jump arcs : Subgraph column alignment
    section Slimming & Expansion
        Plan A : Direct ELK layered engine (-30% size) : Minimal regex Unicode tables
        v0.2.0 : Added 16 new Mermaid diagram types : Zero JS runtime & zero new crates"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("timeline-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
