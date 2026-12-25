# Requirement Diagram

- **Header**: `requirementDiagram`
- **Common Use Case**: Requirements traceability & verification
- **Vector SVG**: [Light SVG](svg/requirement-light.svg) · [Dark SVG](svg/requirement-dark.svg)

## Light Theme Preview (2x Retina)

![Requirement Diagram Light](img/requirement-light.png)

## Dark Theme Preview (2x Retina)

![Requirement Diagram Dark](img/requirement-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"requirementDiagram
    requirement zero_js_runtime {
        id: REQ-001
        text: Render Mermaid diagrams to SVG without any JS runtime or headless browser.
        risk: high
        verifymethod: test
    }
    performanceRequirement render_latency {
        id: REQ-002
        text: Keep typical diagram rendering under 5 ms on desktop CPUs.
        risk: medium
        verifymethod: demonstration
    }
    functionalRequirement safe_svg {
        id: REQ-003
        text: Escape all user labels and bound input size to 64 KiB.
        risk: high
        verifymethod: inspection
    }
    element rust_renderer {
        type: Rust Crate
        docref: src/lib.rs
    }
    element elk_adapter {
        type: Layout Engine
        docref: src/elk.rs
    }
    rust_renderer - satisfies -> zero_js_runtime
    rust_renderer - satisfies -> safe_svg
    elk_adapter - verifies -> render_latency
    zero_js_runtime - derives -> render_latency"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("requirement-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
