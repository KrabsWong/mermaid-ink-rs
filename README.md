# mermaid-ink-rs

https://crates.io/crates/mermaid-ink-rs

[![CI](https://github.com/KrabsWong/mermaid-ink-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/KrabsWong/mermaid-ink-rs/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/mermaid-ink-rs.svg)](https://crates.io/crates/mermaid-ink-rs)
[![Docs.rs](https://docs.rs/mermaid-ink-rs/badge.svg)](https://docs.rs/mermaid-ink-rs)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

Pure Rust Mermaid diagram renderer with ELK orthogonal rounded routing, built-in themes, and self-contained SVG output — **zero JavaScript runtime, zero headless browser, zero network access**.

Ported and extended from [Beautiful Mermaid](https://github.com/lukilabs/beautiful-mermaid) (MIT, Craft Docs) on top of native Rust [`elk-layout`](https://crates.io/crates/elk-layout).

---

## Highlights

- **Pure Rust & Self-Contained**: Compiles directly into your binary or desktop app (e.g. GPUI, Tauri, CLI tools, static site generators) and emits clean, standalone SVG strings.
- **ELK Orthogonal Rounded Routing**: Layered graph layout with balanced node alignment, collision avoidance, subgraph padding guarantees, and crisp rounded orthogonal polylines.
- **17 Built-in Themes**: Includes `ink-light` (warm parchment), `ink-dark` (neutral charcoal + warm gold accent), `github-light`, `github-dark`, `tokyo-night`, `catppuccin-mocha`, `nord`, `dracula`, `solarized-light/dark`, `zinc-light/dark`, and `one-dark`.
- **Two Output APIs**:
  - `render(source, &options) -> Result<String, String>` for ready-to-embed SVG.
  - `layout(source, &options) -> Result<PositionedGraph, String>` for native GPU/canvas renderers that want exact node boxes, group bounds, and routed edge polylines.
- **CJK-Aware Text Metrics**: Estimates proportional Latin and CJK glyph widths and multi-line `<br/>` / `\n` wrapping cleanly without font-file dependencies at layout time.

---

## Supported Capabilities

| Diagram Type | Header(s) | Supported Features |
|---|---|---|
| **Flowchart** | `flowchart TD/TB/LR/RL/BT`, `graph ...` | Node shapes (rect, rounded, stadium, diamond, circle, cylinder, subgraphs), nested subgraphs with direction overrides, solid/dashed/thick edges, edge labels, `style` / `classDef` / `linkStyle` |
| **State** | `stateDiagram`, `stateDiagram-v2` | Simple & composite states, `[*]` start/end pseudo-states, labeled transitions |
| **Sequence** | `sequenceDiagram` | Participants & aliases, solid/dashed sync/async arrows, `alt`/`else`, `loop`, `opt`, notes |
| **Class** | `classDiagram` | Classes, fields/methods, visibility, inheritance/composition/aggregation/association relationships |
| **Entity Relationship** | `erDiagram` | Entities, typed attributes (`PK`, `UK`, `FK`), cardinality (`\|\|--o{`, `\|\|--\|\|`, etc.), relationship labels |
| **XY Chart** | `xychart-beta` | Bar & line series, categorical x-axis, numeric y-axis range & title |

---

## Quick Start

Add `mermaid-ink-rs` to your `Cargo.toml`:

```toml
[dependencies]
mermaid-ink-rs = { git = "https://github.com/KrabsWong/mermaid-ink-rs" }
```

### Render a Flowchart to SVG

```rust
use mermaid_ink_rs::{render, RenderOptions, theme};

fn main() -> Result<(), String> {
    let source = r#"flowchart LR
        A[Query] --> B{Router}
        B -->|Lexical| C[(BM25)]
        B -->|Vector| D[(HNSW)]
        C --> E[Rerank]
        D --> E
    "#;

    let options = RenderOptions {
        colors: theme::theme("ink-dark").expect("built-in theme"),
        transparent: false,
        ..RenderOptions::default()
    };

    let svg = render(source, &options)?;
    assert!(svg.contains("<svg"));
    Ok(())
}
```

### Extract Native Layout Geometry

```rust
use mermaid_ink_rs::{layout, RenderOptions};

fn main() -> Result<(), String> {
    let positioned = layout(
        "flowchart TD\nA[Start] --> B[Finish]",
        &RenderOptions::default(),
    )?;

    for node in &positioned.nodes {
        println!("{}: ({}, {}) {}x{}", node.id, node.x, node.y, node.width, node.height);
    }
    Ok(())
}
```

### CLI & Examples

```sh
# Render all built-in showcase diagrams into assets/
cargo run --example generate_showcase

# Render a single .mmd file across themes
cargo run --example themed

# Run the CLI renderer
cargo run -- input.mmd output_dir/
```

---

## Showcase

All diagrams below are generated directly by [`examples/generate_showcase.rs`](examples/generate_showcase.rs) using `mermaid-ink-rs`.

### 1. Multi-Subgraph System Architecture (`ink-dark`)

![System Architecture Flowchart](assets/architecture-flowchart-dark.svg)

### 2. Multi-Stage Horizontal Cycle (`ink-light`)

![Industry Cycle Flowchart](assets/industry-cycle-light.svg)

### 3. Payment Gateway Sequence (`ink-dark`)

![Payment Sequence Diagram](assets/payment-sequence-dark.svg)

### 4. Composite Order State Machine (`ink-light`)

![Order State Diagram](assets/order-state-light.svg)

### 5. Domain Entity-Relationship Model (`ink-light`)

![Domain ER Diagram](assets/domain-er-light.svg)

### 6. Quarterly Metrics XY Chart (`ink-dark`)

![Metrics XY Chart](assets/metrics-xychart-dark.svg)

---

## License & Attribution

Licensed under the [MIT License](LICENSE).

This project builds on and adapts work from the following open-source projects:

- **[Beautiful Mermaid](https://github.com/lukilabs/beautiful-mermaid)** (MIT License, Copyright © 2026 Craft Docs) — original diagram parsing, layout adaptation, color palettes, and SVG styling ported to native Rust.
- **[elk-rs](https://github.com/openedges/elk-rs)** / **[Eclipse Layout Kernel (ELK)](https://github.com/eclipse-elk/elk)** (`EPL-2.0 OR GPL-3.0-or-later`) — native Rust graph layout engine (`elk-layout`) powering layered node placement and orthogonal edge routing.
- **Rust ecosystem crates**: `serde`, `serde_json`, and `regex` (`MIT OR Apache-2.0`).

See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), [UPSTREAM.json](UPSTREAM.json), and [licenses/](licenses/) for full license texts and checksums.

---

*Built and driven by Gemini 4.*
