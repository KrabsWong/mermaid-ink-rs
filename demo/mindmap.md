# Mindmap

- **Header**: `mindmap`
- **Common Use Case**: Concept mapping & brainstorming trees
- **Vector SVG**: [Light SVG](svg/mindmap-light.svg) · [Dark SVG](svg/mindmap-dark.svg)

## Light Theme Preview (2x Retina)

![Mindmap Light](img/mindmap-light.png)

## Dark Theme Preview (2x Retina)

![Mindmap Dark](img/mindmap-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"mindmap
  root((mermaid-ink-rs))
    Core Engine
      (ELK Layered)
      [SVG Renderer]
      {{17 Themes}}
    Charts & Data
      Pie Chart
      XY Chart
      Quadrant Chart
      Sankey Flow
    Planning & Git
      Gantt Roadmap
      Timeline
      Git Branch Graph
    Architecture
      )C4 Model(
      ))Requirement((
      [Block & Packet]"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("mindmap-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
