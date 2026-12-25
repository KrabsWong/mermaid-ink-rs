# Quadrant Chart

- **Header**: `quadrantChart`
- **Common Use Case**: Priority & effort-impact matrices
- **Vector SVG**: [Light SVG](svg/quadrant-light.svg) · [Dark SVG](svg/quadrant-dark.svg)

## Light Theme Preview (2x Retina)

![Quadrant Chart Light](img/quadrant-light.png)

## Dark Theme Preview (2x Retina)

![Quadrant Chart Dark](img/quadrant-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"quadrantChart
    title Engineering Optimization Priority Matrix
    x-axis Low Effort --> High Effort
    y-axis Low Impact --> High Impact
    quadrant-1 Strategic Bets
    quadrant-2 Quick Wins
    quadrant-3 Defer
    quadrant-4 Re-evaluate
    Direct ELK Layered: [0.24, 0.88]
    Regex Feature Slimming: [0.16, 0.68]
    C4 Diagram Family: [0.66, 0.80]
    Custom Layout Engine: [0.84, 0.72]
    Legacy Log Cleanup: [0.28, 0.24]
    Old Script Migration: [0.74, 0.30]"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("quadrant-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
