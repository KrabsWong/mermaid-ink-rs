# C4 Dynamic

- **Header**: `C4Dynamic`
- **Common Use Case**: Numbered runtime interaction flows
- **Vector SVG**: [Light SVG](svg/c4dynamic-light.svg) · [Dark SVG](svg/c4dynamic-dark.svg)

## Light Theme Preview (2x Retina)

![C4 Dynamic Light](img/c4dynamic-light.png)

## Dark Theme Preview (2x Retina)

![C4 Dynamic Dark](img/c4dynamic-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"C4Dynamic
    title Dynamic Flow: Native Diagram Render Request
    Container(ui, "Editor View", "GPUI", "Displays Markdown document and SVG frames")
    Container(parser, "Diagram Dispatcher", "Rust", "Detects header and parses syntax AST")
    Container(elk, "ELK Layered Engine", "Rust", "Computes layered node boxes and orthogonal routes")
    Container(svg, "SVG Theme Emitter", "Rust", "Resolves theme palette and emits standalone SVG")

    Rel(ui, parser, "Submits Mermaid block", "Rust call")
    Rel(parser, elk, "Builds compound layout graph", "In-memory")
    Rel(elk, svg, "Returns positioned geometry", "PositionedGraph")
    Rel(svg, ui, "Returns self-contained SVG", "UTF-8 String")"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("c4dynamic-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
