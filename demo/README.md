# mermaid-ink-rs Diagram Demos

All **22 supported Mermaid diagram types** rendered natively in pure Rust (zero JS runtime, zero headless browser). Each demo includes copy-pasteable Rust usage examples alongside 2x Retina PNG and lossless SVG outputs.

> Note: This `demo/` directory is maintained in the Git repository for documentation and visual reference only; it is excluded from crates.io packages via `Cargo.toml`'s `include` list.

| # | Diagram Family | Header Prefix | Common Use Case | Demo |
|---:|---|---|---|---|
| 1 | **Flowchart** | `flowchart TB / LR` | System architecture & decision pipelines | [flowchart.md](flowchart.md) |
| 2 | **State Diagram** | `stateDiagram-v2` | Lifecycle & composite state machines | [state.md](state.md) |
| 3 | **Sequence Diagram** | `sequenceDiagram` | Service call flows & protocol handshakes | [sequence.md](sequence.md) |
| 4 | **Class Diagram** | `classDiagram` | Domain objects, interfaces & inheritance | [class.md](class.md) |
| 5 | **Entity Relationship Diagram** | `erDiagram` | Relational schemas & cardinality | [er.md](er.md) |
| 6 | **XY Chart** | `xychart-beta` | Bar & line metrics over time | [xychart.md](xychart.md) |
| 7 | **Pie Chart** | `pie` | Proportional distribution & share breakdown | [pie.md](pie.md) |
| 8 | **Quadrant Chart** | `quadrantChart` | Priority & effort-impact matrices | [quadrant.md](quadrant.md) |
| 9 | **Packet Diagram** | `packet-beta` | Network protocol headers & bit layouts | [packet.md](packet.md) |
| 10 | **Timeline** | `timeline` | Chronological milestones & product evolution | [timeline.md](timeline.md) |
| 11 | **Gantt Chart** | `gantt` | Project schedules, dependencies & milestones | [gantt.md](gantt.md) |
| 12 | **Git Graph** | `gitGraph` | Branching, merging & release flows | [gitgraph.md](gitgraph.md) |
| 13 | **Mindmap** | `mindmap` | Concept mapping & brainstorming trees | [mindmap.md](mindmap.md) |
| 14 | **Requirement Diagram** | `requirementDiagram` | Requirements traceability & verification | [requirement.md](requirement.md) |
| 15 | **C4 Context** | `C4Context` | System context architecture | [c4context.md](c4context.md) |
| 16 | **C4 Container** | `C4Container` | Container-level system architecture | [c4container.md](c4container.md) |
| 17 | **C4 Component** | `C4Component` | Component-level internal structure | [c4component.md](c4component.md) |
| 18 | **C4 Dynamic** | `C4Dynamic` | Numbered runtime interaction flows | [c4dynamic.md](c4dynamic.md) |
| 19 | **C4 Deployment** | `C4Deployment` | Infrastructure & deployment topology | [c4deployment.md](c4deployment.md) |
| 20 | **Sankey Diagram** | `sankey-beta` | Flow volume, conversion & resource allocation | [sankey.md](sankey.md) |
| 21 | **Block Diagram** | `block-beta` | Grid-based module & hardware block layouts | [block.md](block.md) |
| 22 | **Architecture Diagram** | `architecture-beta` | Cloud service topologies with directional ports | [architecture.md](architecture.md) |
