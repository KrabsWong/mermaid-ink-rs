# Architecture Diagram

- **Header**: `architecture-beta`
- **Common Use Case**: Cloud service topologies with directional ports
- **Vector SVG**: [Light SVG](svg/architecture-light.svg) · [Dark SVG](svg/architecture-dark.svg)

## Light Theme Preview (2x Retina)

![Architecture Diagram Light](img/architecture-light.png)

## Dark Theme Preview (2x Retina)

![Architecture Diagram Dark](img/architecture-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"architecture-beta
    group edge(cloud)[Edge Network]
    service cdn(internet)[Global CDN] in edge
    service gw(server)[API Gateway] in edge

    group core(cloud)[Core Platform]
    service api(server)[Order API] in core
    service worker(server)[Async Worker] in core
    service db(database)[Primary DB] in core
    service blob(disk)[Object Storage] in core

    cdn:R --> L:gw
    gw:R --> L:api
    api:B --> T:db
    api:R --> L:worker
    worker:B --> T:blob"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("architecture-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
