# mermaid-ink-rs

https://crates.io/crates/mermaid-ink-rs

[![CI](https://github.com/KrabsWong/mermaid-ink-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/KrabsWong/mermaid-ink-rs/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/mermaid-ink-rs.svg)](https://crates.io/crates/mermaid-ink-rs)
[![Docs.rs](https://docs.rs/mermaid-ink-rs/badge.svg)](https://docs.rs/mermaid-ink-rs)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

Pure Rust Mermaid diagram renderer supporting **22 diagram types** with ELK layered orthogonal rounded routing, native geometric layout engines, built-in themes, and self-contained SVG output — **zero JavaScript runtime, zero headless browser, zero network access**.

Originally ported from [Beautiful Mermaid](https://github.com/lukilabs/beautiful-mermaid) (MIT, Craft Docs) and expanded into a comprehensive pure-Rust renderer directly backed by [`org-eclipse-elk-alg-layered`](https://crates.io/crates/org-eclipse-elk-alg-layered).

---

## Highlights

- **Pure Rust & Self-Contained**: Compiles directly into your binary or desktop app (e.g. GPUI, Tauri, CLI tools, static site generators) and emits clean, standalone SVG strings in milliseconds.
- **22 Supported Diagram Types**: Covers graph diagrams, charts, timelines, Gantt schedules, Git graphs, mindmaps, requirements, the full C4 model family, Sankey flows, block grids, and cloud architecture topologies.
- **Lean Dependency Footprint**: Directly links only `org-eclipse-elk-alg-layered` (skipping 11 unused ELK algorithms and `json5`/`pest` overhead) and trims unused `regex` Unicode tables — **~1.71 MB gzipped** (size-optimized release) for all 22 diagram types combined.
- **ELK Orthogonal Rounded Routing**: Layered graph layout with balanced node alignment, collision avoidance, subgraph padding guarantees, jump arcs, and crisp rounded orthogonal polylines.
- **17 Built-in Themes**: Includes `ink-light` (warm parchment), `ink-dark` (neutral charcoal + warm gold accent), `github-light`, `github-dark`, `tokyo-night`, `catppuccin-mocha`, `nord`, `dracula`, `solarized-light/dark`, `zinc-light/dark`, and `one-dark`.
- **Two Output APIs**:
  - `render(source, &options) -> Result<String, String>` for ready-to-embed SVG across all 22 diagram types.
  - `layout(source, &options) -> Result<PositionedGraph, String>` for native GPU/canvas renderers that want exact node boxes, group bounds, and routed edge polylines.
- **CJK-Aware Text Metrics**: Estimates proportional Latin and CJK glyph widths with word-boundary English / character-boundary CJK wrapping and `<br/>` / `\n` support without font-file dependencies at layout time.

---

## Supported Capabilities (22 Diagram Types)

Browse runnable Rust code examples and 2x Retina light/dark previews for every diagram type in **[demo/README.md](demo/README.md)**.

| # | Diagram Type | Header(s) | Supported Features | Demo |
|---:|---|---|---|---|
| 1 | **Flowchart** | `flowchart TD/TB/LR/RL/BT`, `graph ...` | Node shapes (rect, rounded, stadium, diamond, circle, cylinder, subgraphs), nested subgraphs with direction overrides, solid/dashed/thick edges, jump arcs, `style` / `classDef` / `linkStyle` | [flowchart.md](demo/flowchart.md) |
| 2 | **State** | `stateDiagram`, `stateDiagram-v2` | Simple & composite states, `[*]` start/end pseudo-states, labeled transitions | [state.md](demo/state.md) |
| 3 | **Sequence** | `sequenceDiagram` | Participants & aliases, solid/dashed sync/async arrows, activations, `alt`/`else`, `loop`, `opt`, notes | [sequence.md](demo/sequence.md) |
| 4 | **Class** | `classDiagram` | Classes, fields/methods, visibility, inheritance/composition/aggregation/association relationships | [class.md](demo/class.md) |
| 5 | **Entity Relationship** | `erDiagram` | Entities, typed attributes (`PK`, `UK`, `FK`), cardinality (`\|\|--o{`, `\|\|--\|\|`, etc.), relationship labels | [er.md](demo/er.md) |
| 6 | **XY Chart** | `xychart-beta`, `xychart` | Vertical & horizontal bar/line series, categorical x-axis, numeric y-axis range & title | [xychart.md](demo/xychart.md) |
| 7 | **Pie Chart** | `pie` | `showData`, titles, luminance-aware percentage labels, single-slice full circle, color-coded legend | [pie.md](demo/pie.md) |
| 8 | **Quadrant Chart** | `quadrantChart` | 2×2 theme-tinted quadrants, paired/single x & y axis labels, collision-avoiding point labels | [quadrant.md](demo/quadrant.md) |
| 9 | **Packet** | `packet-beta`, `packet` | 32-bit RFC-style header rows, bit ruler, absolute/single/`+bits` ranges, cross-row auto-splitting | [packet.md](demo/packet.md) |
| 10 | **Timeline** | `timeline` | Sections, chronological milestone spine, period pills, continuation events (`:`), wrapped event cards | [timeline.md](demo/timeline.md) |
| 11 | **Gantt** | `gantt` | `dateFormat`, `axisFormat`, `excludes weekends`, `after` dependency chains, `done`/`active`/`crit`/`milestone` | [gantt.md](demo/gantt.md) |
| 12 | **Git Graph** | `gitGraph` | `LR`/`TB`/`BT` lanes, `branch`, `checkout`/`switch`, `commit`, `merge`, `cherry-pick`, `tag`, `HIGHLIGHT`/`REVERSE` | [gitgraph.md](demo/gitgraph.md) |
| 13 | **Mindmap** | `mindmap` | Indentation tree, balanced left-right layout, 7 shapes (circle, rounded, rect, cloud, hexagon, bang, pill) | [mindmap.md](demo/mindmap.md) |
| 14 | **Requirement** | `requirementDiagram` | All requirement/element block types (`id`, `text`, `risk`, `verifymethod`), `satisfies`/`verifies`/`derives`/`traces` edges | [requirement.md](demo/requirement.md) |
| 15 | **C4 Context** | `C4Context` | `Person`, `System`, `SystemDb`, `SystemQueue`, `_Ext` variants, nested boundaries, `Rel`/`BiRel` | [c4context.md](demo/c4context.md) |
| 16 | **C4 Container** | `C4Container` | Container cards with technology labels, databases, queues, nested `Container_Boundary` | [c4container.md](demo/c4container.md) |
| 17 | **C4 Component** | `C4Component` | Component cards, internal boundaries, orthogonal labeled relationship arrows | [c4component.md](demo/c4component.md) |
| 18 | **C4 Dynamic** | `C4Dynamic` | Auto-numbered runtime interaction steps (`1.`, `2.`, ...) and explicit `RelIndex` badges | [c4dynamic.md](demo/c4dynamic.md) |
| 19 | **C4 Deployment** | `C4Deployment` | Recursive `Deployment_Node` / `Node` infrastructure hierarchy and container workloads | [c4deployment.md](demo/c4deployment.md) |
| 20 | **Sankey** | `sankey-beta`, `sankey` | Quoted CSV links, topological layering, barycenter crossing reduction, gradient flow ribbons | [sankey.md](demo/sankey.md) |
| 21 | **Block** | `block-beta`, `block` | Explicit `columns N`, `:span`, `space`, nested `block ... end`, shaped cards, directional block arrows, edges | [block.md](demo/block.md) |
| 22 | **Architecture** | `architecture-beta`, `architecture` | `group`/`service`/`junction`, built-in vector icons (`cloud`, `database`, `disk`, `internet`, `server`), `L`/`R`/`T`/`B` port routing | [architecture.md](demo/architecture.md) |

---

## Quick Start

Add `mermaid-ink-rs` to your `Cargo.toml`:

```toml
[dependencies]
mermaid-ink-rs = "0.2"
```

Or track the latest development version from GitHub:

```toml
[dependencies]
mermaid-ink-rs = { git = "https://github.com/KrabsWong/mermaid-ink-rs" }
```

### Render Any Supported Diagram to SVG

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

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
use mermaid_ink_rs::{RenderOptions, layout};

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
# Render built-in showcase diagrams into assets/
cargo run --example generate_showcase

# Render a single .mmd file across themes
cargo run --example themed

# Run the CLI renderer (emits light.svg & dark.svg)
cargo run -- input.mmd output_dir/
```

---

## Showcase

All diagrams below are rendered natively in pure Rust using `mermaid-ink-rs`. See **[demo/README.md](demo/README.md)** for full Rust usage code and light/dark previews of all 22 diagram types.

### Core Graph & Chart Showcase

#### 1. Multi-Subgraph System Architecture (`flowchart` · `ink-dark`)

![System Architecture Flowchart](assets/architecture-flowchart-dark.svg)

#### 2. Payment Gateway Sequence (`sequenceDiagram` · `ink-dark`)

![Payment Sequence Diagram](assets/payment-sequence-dark.svg)

#### 3. Composite Order State Machine (`stateDiagram-v2` · `ink-light`)

![Order State Diagram](assets/order-state-light.svg)

#### 4. Domain Entity-Relationship Model (`erDiagram` · `ink-light`)

![Domain ER Diagram](assets/domain-er-light.svg)

#### 5. Quarterly Metrics XY Chart (`xychart-beta` · `ink-dark`)

![Metrics XY Chart](assets/metrics-xychart-dark.svg)

### Expanded Diagram Showcase (2x Retina Previews)

#### 6. Cloud Service Topology (`architecture-beta` · [Rust Demo](demo/architecture.md))

![Architecture Diagram](demo/img/architecture-light.png)

#### 7. Conversion & Traffic Flow (`sankey-beta` · [Rust Demo](demo/sankey.md))

![Sankey Diagram](demo/img/sankey-light.png)

#### 8. Delivery Roadmap (`gantt` · [Rust Demo](demo/gantt.md))

![Gantt Chart](demo/img/gantt-light.png)

#### 9. Branch & Release Flow (`gitGraph` · [Rust Demo](demo/gitgraph.md))

![Git Graph](demo/img/gitgraph-dark.png)

#### 10. Balanced Concept Tree (`mindmap` · [Rust Demo](demo/mindmap.md))

![Mindmap](demo/img/mindmap-light.png)

#### 11. System Context Architecture (`C4Context` · [Rust Demo](demo/c4context.md))

![C4 Context](demo/img/c4context-light.png)

#### 12. Nested Pipeline Grid (`block-beta` · [Rust Demo](demo/block.md))

![Block Diagram](demo/img/block-dark.png)

#### 13. TCP Protocol Header (`packet-beta` · [Rust Demo](demo/packet.md))

![Packet Diagram](demo/img/packet-dark.png)

---

## License & Attribution

Licensed under the [MIT License](LICENSE).

This project builds on and adapts work from the following open-source projects:

- **[Beautiful Mermaid](https://github.com/lukilabs/beautiful-mermaid)** (MIT License, Copyright © 2026 Craft Docs) — original flowchart, state, sequence, class, ER, and XY chart parsing, layout adaptation, color palettes, and SVG styling ported to native Rust.
- **[elk-rs](https://github.com/openedges/elk-rs)** / **[Eclipse Layout Kernel (ELK)](https://github.com/eclipse-elk/elk)** (`EPL-2.0 OR GPL-3.0-or-later`) — native Rust layered layout engine (`org-eclipse-elk-alg-layered`, `org-eclipse-elk-core`, `org-eclipse-elk-graph`) powering layered node placement and orthogonal edge routing.
- **Rust ecosystem crates**: `serde`, `serde_json`, and `regex` (`MIT OR Apache-2.0`).

See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), [UPSTREAM.json](UPSTREAM.json), and [licenses/](licenses/) for full license texts and checksums.

---

*Built and driven by Gemini 4.*
