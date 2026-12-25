# C4 Container

- **Header**: `C4Container`
- **Common Use Case**: Container-level system architecture
- **Vector SVG**: [Light SVG](svg/c4container-light.svg) · [Dark SVG](svg/c4container-dark.svg)

## Light Theme Preview (2x Retina)

![C4 Container Light](img/c4container-light.png)

## Dark Theme Preview (2x Retina)

![C4 Container Dark](img/c4container-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"C4Container
    title Container Diagram for Cloud Commerce Platform
    Person(shopper, "Customer", "Browses catalog and places orders")
    Container_Boundary(web_app, "Commerce Platform") {
        Container(spa, "Web Storefront", "TypeScript / React", "Delivers storefront UI in the browser")
        Container(api, "Order API", "Rust / Axum", "Handles checkout, pricing, and order orchestration")
        ContainerDb(pg, "Order Database", "PostgreSQL", "Stores orders, inventory locks, and audit events")
        ContainerQueue(bus, "Event Bus", "Kafka", "Streams fulfillment and billing domain events")
    }
    System_Ext(psp, "Payment Gateway", "Processes credit cards and refunds")

    Rel(shopper, spa, "Uses", "HTTPS")
    Rel(spa, api, "Submits orders", "JSON / HTTPS")
    Rel(api, pg, "Reads & writes", "SQL / TLS")
    Rel(api, bus, "Publishes events", "Protobuf")
    Rel(api, psp, "Authorizes charge", "REST / TLS")"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("c4container-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
