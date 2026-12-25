# State Diagram

- **Header**: `stateDiagram-v2`
- **Common Use Case**: Lifecycle & composite state machines
- **Vector SVG**: [Light SVG](svg/state-light.svg) · [Dark SVG](svg/state-dark.svg)

## Light Theme Preview (2x Retina)

![State Diagram Light](img/state-light.png)

## Dark Theme Preview (2x Retina)

![State Diagram Dark](img/state-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"stateDiagram-v2
    [*] --> Draft
    Draft --> Validating : submit
    Validating --> Rejected : invalid_payload
    Validating --> PendingPayment : validated

    state Processing {
        [*] --> PaymentAuthorized
        PaymentAuthorized --> AllocatingInventory : capture_ok
        AllocatingInventory --> Packing : stock_reserved
        Packing --> ReadyToShip : label_printed
    }

    PendingPayment --> Processing : payment_settled
    PendingPayment --> Cancelled : timeout_15m
    Processing --> Shipped : carrier_pickup
    Shipped --> Delivered : pod_confirmed
    Delivered --> [*]
    Rejected --> [*]
    Cancelled --> [*]"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("state-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
