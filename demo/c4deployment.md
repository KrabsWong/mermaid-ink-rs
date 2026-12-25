# C4 Deployment

- **Header**: `C4Deployment`
- **Common Use Case**: Infrastructure & deployment topology
- **Vector SVG**: [Light SVG](svg/c4deployment-light.svg) · [Dark SVG](svg/c4deployment-dark.svg)

## Light Theme Preview (2x Retina)

![C4 Deployment Light](img/c4deployment-light.png)

## Dark Theme Preview (2x Retina)

![C4 Deployment Dark](img/c4deployment-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"C4Deployment
    title Deployment Diagram for Production Edge Cluster
    Deployment_Node(region, "AWS us-east-1", "Cloud Region") {
        Deployment_Node(vpc, "Production VPC", "Private Network") {
            Deployment_Node(eks, "EKS Worker Nodes", "Kubernetes 1.31") {
                Container(api, "Render Service", "Rust Binary", "Stateless SVG rendering workers")
            }
            Deployment_Node(rds, "Aurora Cluster", "PostgreSQL 16") {
                ContainerDb(db, "Primary DB", "PostgreSQL", "Stores workspace metadata and usage logs")
            }
        }
    }
    Deployment_Node(cdn, "Global Edge CDN", "CloudFront") {
        Container(edge, "Edge Cache", "HTTP/3", "Caches immutable rendered diagram assets")
    }

    Rel(edge, api, "Forwards cache misses", "HTTPS / gRPC")
    Rel(api, db, "Persists render metrics", "TLS / SQL")"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("c4deployment-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
