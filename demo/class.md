# Class Diagram

- **Header**: `classDiagram`
- **Common Use Case**: Domain objects, interfaces & inheritance
- **Vector SVG**: [Light SVG](svg/class-light.svg) · [Dark SVG](svg/class-dark.svg)

## Light Theme Preview (2x Retina)

![Class Diagram Light](img/class-light.png)

## Dark Theme Preview (2x Retina)

![Class Diagram Dark](img/class-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"classDiagram
    class Renderer {
        <<interface>>
        +render(source: str, opts: RenderOptions) Result
        +layout(source: str, opts: RenderOptions) PositionedGraph
    }
    class ElkLayeredEngine {
        -node_spacing: f64
        -layer_spacing: f64
        +layout_value(input: Value) Result
    }
    class ThemePalette {
        +bg: String
        +fg: String
        +accent: Option~String~
        +resolve() Palette
    }
    class SvgEmitter {
        +transparent: bool
        +font: String
        +emit(graph: PositionedGraph) String
    }
    Renderer <|.. ElkLayeredEngine : implements
    ElkLayeredEngine --> SvgEmitter : feeds geometry
    SvgEmitter --> ThemePalette : resolves colors"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("class-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
