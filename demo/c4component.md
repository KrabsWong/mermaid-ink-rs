# C4 Component

- **Header**: `C4Component`
- **Common Use Case**: Component-level internal structure
- **Vector SVG**: [Light SVG](svg/c4component-light.svg) · [Dark SVG](svg/c4component-dark.svg)

## Light Theme Preview (2x Retina)

![C4 Component Light](img/c4component-light.png)

## Dark Theme Preview (2x Retina)

![C4 Component Dark](img/c4component-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"C4Component
    title Component Diagram for mermaid-ink-rs Crate
    Container_Boundary(crate, "mermaid-ink-rs Library") {
        Component(dispatch, "Header Dispatcher", "src/lib.rs", "Detects diagram family and decodes XML entities")
        Component(parsers, "Family Parsers", "src/*.rs", "Parses 22 Mermaid diagram syntaxes into typed IR")
        Component(elk, "ELK Layered Adapter", "src/elk.rs", "Computes layered node placement and orthogonal routing")
        Component(geom, "Native Geometry Solvers", "src/*.rs", "Pure Rust math engines for charts, timelines, and grids")
        Component(theme, "Theme & SVG Emitter", "src/theme.rs", "Resolves 17 palettes and emits standalone SVG")
    }

    Rel(dispatch, parsers, "Routes decoded source")
    Rel(parsers, elk, "Sends graph families")
    Rel(parsers, geom, "Sends geometric families")
    Rel(elk, theme, "Passes positioned graph")
    Rel(geom, theme, "Passes computed shapes")"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("c4component-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
