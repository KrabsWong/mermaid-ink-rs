use mermaid_ink_rs::{RenderOptions, render, theme};
use std::fs;
use std::path::Path;

fn options(theme_name: &str) -> RenderOptions {
    RenderOptions {
        colors: theme::theme(theme_name).expect("built-in theme"),
        ..RenderOptions::default()
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let assets = Path::new("assets");
    fs::create_dir_all(assets)?;

    let architecture_flowchart = r#"flowchart TB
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
    Assembler --> Edge
"#;

    let industry_cycle = r#"flowchart LR
    subgraph S1[1. Trough]
        A1[Capex Reset\nUtilization Bottoming]
    end
    subgraph S2[2. Recovery]
        B1[Automotive & Industrial\nSelective Restocking]
        B2[Analog & Power\nEarly-Mid Cycle]
    end
    subgraph S3[3. Expansion]
        C1[Equipment & Materials\nLate-Cycle Lagging]
        C2[Foundry\nLeading-Edge Tight]
        C3[AI Compute\nCapacity Expansion]
    end
    subgraph S4[4. Peak]
        D1[Memory\nNAND Peak / DRAM Plateau]
    end
    subgraph S5[5. Downturn]
        E1[Inventory Correction\nMargin Compression]
    end

    S1 --> S2 --> S3 --> S4 --> S5
"#;

    let payment_sequence = r#"sequenceDiagram
    participant App as Mobile Client
    participant GW as Payment Gateway
    participant Risk as Risk Engine
    participant Ledger as Core Ledger
    participant PSP as Card Network

    App->>GW: POST /v1/payments (idempotencyKey)
    GW->>Risk: Score transaction (device, velocity, geo)
    alt High risk score
        Risk-->>GW: Challenge required (3DS2)
        GW-->>App: 202 Action Required
    else Low risk score
        Risk-->>GW: Approved
        GW->>Ledger: Reserve funds (pending hold)
        Ledger-->>GW: Hold confirmed
    end
    loop Retry up to 3x on transient 5xx
        GW->>PSP: Authorize & capture
        PSP-->>GW: 200 Settled
    end
    GW->>Ledger: Commit double-entry journal
    opt Webhook subscribed
        GW--)App: Async payment.succeeded event
    end
    GW-->>App: 201 Payment Captured
"#;

    let order_state = r#"stateDiagram-v2
    [*] --> Draft
    Draft --> Validating : submit
    Validating --> Rejected : invalid_payload
    Validating --> PendingPayment : validated

    state Processing {
        [*] --> PaymentAuthorized
        PaymentAuthorized --> AllocatingInventory : capture_ok
        AllocatingInventory --> Packing : stock_reserved
        Packing --> ReadyToShip : label_printed
    }

    PendingPayment --> Processing : payment_settled
    PendingPayment --> Cancelled : timeout_15m
    Processing --> Shipped : carrier_pickup
    Shipped --> Delivered : pod_confirmed
    Delivered --> [*]
    Rejected --> [*]
    Cancelled --> [*]
"#;

    let domain_er = r#"erDiagram
    ORGANIZATION ||--o{ WORKSPACE : owns
    WORKSPACE ||--o{ PROJECT : contains
    PROJECT ||--o{ GOAL : tracks
    GOAL ||--o{ STEP : decomposes_into
    GOAL ||--o{ ARTIFACT : produces
    AGENT_RUN ||--o{ STEP : executes

    ORGANIZATION {
        uuid id PK
        string slug UK
        string plan_tier
    }
    GOAL {
        bigint id PK
        string title
        string stage
        timestamp created_at
    }
    AGENT_RUN {
        bigint id PK
        string provider
        string status
        int duration_ms
    }
"#;

    let metrics_xychart = r#"xychart-beta
    title "Quarterly Throughput & P95 Latency"
    x-axis [Q1, Q2, Q3, Q4, Q1+, Q2+]
    y-axis "Requests (k/min)" 0 --> 120
    bar [38, 52, 69, 84, 96, 112]
    line [32, 46, 61, 78, 91, 108]
"#;

    let cases = [
        (
            "architecture-flowchart-dark.svg",
            architecture_flowchart,
            "ink-dark",
        ),
        ("industry-cycle-light.svg", industry_cycle, "ink-light"),
        ("payment-sequence-dark.svg", payment_sequence, "ink-dark"),
        ("order-state-light.svg", order_state, "ink-light"),
        ("domain-er-light.svg", domain_er, "ink-light"),
        ("metrics-xychart-dark.svg", metrics_xychart, "ink-dark"),
    ];

    for (filename, source, palette) in cases {
        let svg = render(source, &options(palette))?;
        let out_path = assets.join(filename);
        fs::write(&out_path, svg)?;
        println!("Generated {}", out_path.display());
    }

    Ok(())
}
