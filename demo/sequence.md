# Sequence Diagram

- **Header**: `sequenceDiagram`
- **Common Use Case**: Service call flows & protocol handshakes
- **Vector SVG**: [Light SVG](svg/sequence-light.svg) · [Dark SVG](svg/sequence-dark.svg)

## Light Theme Preview (2x Retina)

![Sequence Diagram Light](img/sequence-light.png)

## Dark Theme Preview (2x Retina)

![Sequence Diagram Dark](img/sequence-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"sequenceDiagram
    participant App as Mobile Client
    participant GW as Payment Gateway
    participant Risk as Risk Engine
    participant Ledger as Core Ledger
    participant PSP as Card Network

    App->>GW: POST /v1/payments (idempotencyKey)
    GW->>Risk: Score transaction (device, velocity, geo)
    alt High risk score
        Risk-->>GW: Challenge required (3DS2)
        GW-->>App: 202 Action Required
    else Low risk score
        Risk-->>GW: Approved
        GW->>Ledger: Reserve funds (pending hold)
        Ledger-->>GW: Hold confirmed
    end
    loop Retry up to 3x on transient 5xx
        GW->>PSP: Authorize & capture
        PSP-->>GW: 200 Settled
    end
    GW->>Ledger: Commit double-entry journal
    opt Webhook subscribed
        GW--)App: Async payment.succeeded event
    end
    GW-->>App: 201 Payment Captured"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("sequence-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
