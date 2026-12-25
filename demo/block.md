# Block Diagram

- **Header**: `block-beta`
- **Common Use Case**: Grid-based module & hardware block layouts
- **Vector SVG**: [Light SVG](svg/block-light.svg) · [Dark SVG](svg/block-dark.svg)

## Light Theme Preview (2x Retina)

![Block Diagram Light](img/block-light.png)

## Dark Theme Preview (2x Retina)

![Block Diagram Dark](img/block-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"block-beta
    columns 3
    client(["Client Request"]):3
    down1<["Ingress"]>(down):3
    block:pipeline:3
        columns 3
        auth["Auth Filter"]
        router{"Semantic Router"}
        cache[("L2 Cache")]
    end
    space
    down2<["Dispatch"]>(down)
    space
    worker1["Lexical Worker"]
    worker2["Vector Worker"]
    telemetry[("Metrics Store")]
    auth --> router
    router --> cache
    worker1 --> telemetry
    worker2 --> telemetry"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("block-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
