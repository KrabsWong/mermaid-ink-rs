# Pie Chart

- **Header**: `pie`
- **Common Use Case**: Proportional distribution & share breakdown
- **Vector SVG**: [Light SVG](svg/pie-light.svg) · [Dark SVG](svg/pie-dark.svg)

## Light Theme Preview (2x Retina)

![Pie Chart Light](img/pie-light.png)

## Dark Theme Preview (2x Retina)

![Pie Chart Dark](img/pie-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"pie showData
    title Engineering Effort Distribution
    "Architecture & Design" : 24
    "Core Rust Implementation" : 44
    "Testing & Benchmarks" : 20
    "Documentation & Review" : 12"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("pie-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
