# Entity Relationship Diagram

- **Header**: `erDiagram`
- **Common Use Case**: Relational schemas & cardinality
- **Vector SVG**: [Light SVG](svg/er-light.svg) · [Dark SVG](svg/er-dark.svg)

## Light Theme Preview (2x Retina)

![Entity Relationship Diagram Light](img/er-light.png)

## Dark Theme Preview (2x Retina)

![Entity Relationship Diagram Dark](img/er-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"erDiagram
    ORGANIZATION ||--o{ WORKSPACE : owns
    WORKSPACE ||--o{ PROJECT : contains
    PROJECT ||--o{ GOAL : tracks
    GOAL ||--o{ STEP : decomposes_into
    GOAL ||--o{ ARTIFACT : produces
    AGENT_RUN ||--o{ STEP : executes

    ORGANIZATION {
        uuid id PK
        string slug UK
        string plan_tier
    }
    GOAL {
        bigint id PK
        string title
        string stage
        timestamp created_at
    }
    AGENT_RUN {
        bigint id PK
        string provider
        string status
        int duration_ms
    }"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("er-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
