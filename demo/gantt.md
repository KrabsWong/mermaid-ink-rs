# Gantt Chart

- **Header**: `gantt`
- **Common Use Case**: Project schedules, dependencies & milestones
- **Vector SVG**: [Light SVG](svg/gantt-light.svg) · [Dark SVG](svg/gantt-dark.svg)

## Light Theme Preview (2x Retina)

![Gantt Chart Light](img/gantt-light.png)

## Dark Theme Preview (2x Retina)

![Gantt Chart Dark](img/gantt-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"gantt
    title Release v0.2 Delivery Roadmap
    dateFormat YYYY-MM-DD
    axisFormat %m-%d
    excludes weekends
    section Core Slimming
        Direct ELK Layered Adapter :done, elk1, 2026-01-05, 3d
        Regex Feature Trimming     :done, reg1, after elk1, 2d
        Pixel Parity Verification  :milestone, m1, after reg1, 0d
    section Diagram Expansion
        Geometry Charts Batch 1    :done, b1, after m1, 3d
        Gantt, GitGraph & Mindmap  :done, b2, after b1, 4d
        Requirement & C4 Family    :active, b3, after b2, 4d
        Sankey, Block & Arch       :crit, b4, after b3, 4d
        v0.2 Release Cut           :milestone, m2, after b4, 0d"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("gantt-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
