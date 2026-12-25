# C4 Context

- **Header**: `C4Context`
- **Common Use Case**: System context architecture
- **Vector SVG**: [Light SVG](svg/c4context-light.svg) · [Dark SVG](svg/c4context-dark.svg)

## Light Theme Preview (2x Retina)

![C4 Context Light](img/c4context-light.png)

## Dark Theme Preview (2x Retina)

![C4 Context Dark](img/c4context-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"C4Context
    title System Context for Meridian Documentation Platform
    Person(author, "Technical Author", "Writes Markdown specifications and architecture diagrams")
    System_Boundary(b0, "Meridian Platform") {
        System(meridian, "Meridian Reader", "Native desktop reader with embedded SVG diagram renderer")
        SystemDb(cache, "Local Asset Cache", "Stores compiled SVG fragments and theme tokens")
    }
    System_Ext(git, "Git Repository", "Hosts versioned docs and Mermaid sources")
    System_Ext(ci, "CI Pipeline", "Validates diagrams and builds static release sites")

    Rel(author, meridian, "Previews diagrams in", "Local IPC")
    Rel(meridian, cache, "Reads & writes", "SQLite")
    Rel(meridian, git, "Pulls Markdown from", "HTTPS / SSH")
    Rel(ci, git, "Checks out commits from", "Git")"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("c4context-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
