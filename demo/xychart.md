# XY Chart

- **Header**: `xychart-beta`
- **Common Use Case**: Bar & line metrics over time
- **Vector SVG**: [Light SVG](svg/xychart-light.svg) · [Dark SVG](svg/xychart-dark.svg)

## Light Theme Preview (2x Retina)

![XY Chart Light](img/xychart-light.png)

## Dark Theme Preview (2x Retina)

![XY Chart Dark](img/xychart-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"xychart-beta
    title "Quarterly Throughput & P95 Latency"
    x-axis [Q1, Q2, Q3, Q4, Q1+, Q2+]
    y-axis "Requests (k/min)" 0 --> 120
    bar [38, 52, 69, 84, 96, 112]
    line [32, 46, 61, 78, 91, 108]"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("xychart-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
