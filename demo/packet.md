# Packet Diagram

- **Header**: `packet-beta`
- **Common Use Case**: Network protocol headers & bit layouts
- **Vector SVG**: [Light SVG](svg/packet-light.svg) · [Dark SVG](svg/packet-dark.svg)

## Light Theme Preview (2x Retina)

![Packet Diagram Light](img/packet-light.png)

## Dark Theme Preview (2x Retina)

![Packet Diagram Dark](img/packet-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"packet-beta
title TCP Header Structure
0-15: "Source Port"
16-31: "Destination Port"
32-63: "Sequence Number"
64-95: "Acknowledgment Number"
96-99: "Data Offset"
100-105: "Reserved"
106: "URG"
107: "ACK"
108: "PSH"
109: "RST"
110: "SYN"
111: "FIN"
112-127: "Window Size"
128-143: "Checksum"
144-159: "Urgent Pointer"
160-191: "Options & Padding""#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("packet-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
