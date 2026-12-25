# Sankey Diagram

- **Header**: `sankey-beta`
- **Common Use Case**: Flow volume, conversion & resource allocation
- **Vector SVG**: [Light SVG](svg/sankey-light.svg) · [Dark SVG](svg/sankey-dark.svg)

## Light Theme Preview (2x Retina)

![Sankey Diagram Light](img/sankey-light.png)

## Dark Theme Preview (2x Retina)

![Sankey Diagram Dark](img/sankey-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"sankey-beta
Organic Search,Landing Page,420
Direct Traffic,Landing Page,260
Referral Links,Landing Page,140
Landing Page,Interactive Demo,510
Landing Page,Documentation,310
Interactive Demo,Sign Up,280
Interactive Demo,Exit,230
Documentation,Sign Up,175
Documentation,Exit,135
Sign Up,Active Team,310
Sign Up,Trial Only,145"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("sankey-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
