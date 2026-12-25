# Flowchart

- **Header**: `flowchart TB / LR`
- **Common Use Case**: System architecture & decision pipelines
- **Vector SVG**: [Light SVG](svg/flowchart-light.svg) · [Dark SVG](svg/flowchart-dark.svg)

## Light Theme Preview (2x Retina)

![Flowchart Light](img/flowchart-light.png)

## Dark Theme Preview (2x Retina)

![Flowchart Dark](img/flowchart-dark.png)

## Rust Usage Example

```rust
use mermaid_ink_rs::{RenderOptions, render, theme};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"flowchart TB
    Client([Web / Mobile Client]) --> Edge[API Gateway & WAF]
    Client -.->|Realtime Stream| SSE[SSE / WebSocket Hub]

    subgraph Ingress[Edge & Auth Layer]
        direction LR
        Edge --> Auth{JWT & Rate Limit}
        Auth -->|Allowed| Router[Semantic Query Router]
        Auth -->|Throttled| Reject([429 Backpressure])
    end

    subgraph Retrieval[Hybrid Retrieval Pipeline]
        direction TB
        Router -->|Lexical| BM25[(BM25 Inverted Index)]
        Router -->|Dense Vector| HNSW[(HNSW Vector Store)]
        BM25 --> RRF[Reciprocal Rank Fusion]
        HNSW --> RRF
        RRF --> Rerank[Cross-Encoder Reranker]
    end

    subgraph Execution[Orchestration & Observability]
        direction TB
        Rerank --> Cache[(Semantic L2 Cache)]
        Cache -->|Miss| LLM[Reasoning Worker Pool]
        Cache -->|Hit| Assembler[Response Assembler]
        LLM --> Assembler
        LLM -.->|Traces| Telemetry[(OpenTelemetry & Metrics)]
    end

    Assembler --> SSE
    Assembler --> Edge"#;

    for (variant, palette) in [("light", "zinc-light"), ("dark", "zinc-dark")] {
        let options = RenderOptions {
            colors: theme::theme(palette).ok_or("built-in theme")?,
            ..RenderOptions::default()
        };
        let svg = render(source, &options)?;
        std::fs::write(format!("flowchart-{variant}.svg"), svg)?;
    }
    Ok(())
}
```
