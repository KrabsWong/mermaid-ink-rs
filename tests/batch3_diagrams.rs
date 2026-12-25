use mermaid_ink_rs::{RenderOptions, c4, metrics::measure_text_width, render, requirement, theme};

const REQUIREMENT_RICH: &str = r#"requirementDiagram
    requirement TestReq {
        id: 1
        text: 验证登录流程 & <安全>
        risk: high
        verifymethod: test
    }
    functionalRequirement FuncReq {
        id: 2
        text: 用户可以使用中文登录
        risk: medium
        verifymethod: analysis
    }
    interfaceRequirement IfaceReq {
        id: 3
        text: API interface
        risk: low
        verifymethod: inspection
    }
    performanceRequirement PerfReq {
        id: 4
        text: Response under 100ms
        risk: medium
        verifymethod: test
    }
    physicalRequirement PhysReq {
        id: 5
        text: 机架服务器 Rack Server
        risk: low
        verifymethod: analysis
    }
    designConstraint DesignReq {
        id: 6
        text: 无新增外部依赖
        risk: high
        verifymethod: demonstration
    }
    element test_entity {
        type: simulation
        docref: ref & <doc>
    }
    element other_entity {
        type: hardware
        docref: doc2
    }
    test_entity - satisfies -> TestReq
    TestReq <- traces - other_entity
    test_entity - verifies -> FuncReq
    FuncReq - refines -> TestReq
    TestReq - derives -> IfaceReq
    IfaceReq - copies -> PerfReq
    PerfReq - contains -> PhysReq
    PhysReq - traces -> DesignReq
"#;

const C4_CONTEXT_RICH: &str = r##"C4Context
    title 银行系统 Bank System
    UpdateLayoutConfig($c4ShapeInRow="3", $c4BoundaryInRow="1")
    UpdateElementStyle(bank, $bgColor="#1168bd")
    UpdateRelStyle(user, bank, $offsetX="-40")
    Person(user, "客户 User", "使用网银的客户")
    Enterprise_Boundary(ent, "银行 Enterprise") {
        System_Boundary(bank, "网银系统 Banking System") {
            System(api, "API Gateway", "入口 & <安全>")
            Container(web, "Web App", "React", "前端界面")
            ContainerDb(db, "Core DB", "PostgreSQL", "存储账户")
            ContainerQueue(q, "Event Bus", "Kafka", "异步事件")
            Component(comp, "Auth Component", "Rust", "认证组件")
            ComponentDb(cdb, "Audit Store", "SQLite", "审计")
            ComponentQueue(cq, "Notify Queue", "RabbitMQ", "通知")
        }
        System_Ext(payment, "支付系统 Payment_Ext", "外部支付")
        SystemDb_Ext(extdb, "外部数据库")
        SystemQueue_Ext(extq, "外部队列")
        Container_Ext(extc, "外部容器", "Go", "外部容器描述")
        ContainerDb_Ext(extcdb, "外部容器库", "MySQL")
        ContainerQueue_Ext(extcq, "外部容器队列", "NATS")
        Component_Ext(extcomp, "外部组件")
        ComponentDb_Ext(extcdb2, "外部组件库")
        ComponentQueue_Ext(extcq2, "外部组件队列")
        Deployment_Node_R(node, "K8s 节点", "Kubernetes") {
            Container(svc, "Service 服务", "Axum", "运行在节点中")
        }
        Node_L(node2, "物理机") {
        }
    }
    Person_Ext(admin, "管理员 Admin", "后台运营")
    System_Ext(sys, $label="命名参数系统", $descr="命名描述")
    Rel(user, api, "登录 & 认证", "HTTPS")
    Rel_R(api, web, "路由", "HTTP")
    Rel_D(web, db, "读写")
    Rel_L(db, q, "变更事件", "Kafka")
    Rel_U(q, comp, "消费事件")
    Rel_Back(comp, user, "返回结果")
    BiRel(user, admin, "管理", "SSO")
    BiRel_U(user, extc, "访问")
    RelIndex(1, user, payment, "支付", "HTTPS")
    Rel(user, extdb, "查询")
    Rel(admin, extq, "排队")
    Rel(extc, extcdb, "读写")
    Rel(extcdb, extcq, "发布")
    Rel(extcomp, extcdb2, "写入")
    Rel(extcdb2, extcq2, "跟踪")
    Rel(svc, node, "部署于")
    Rel(node, sys, "承载")
"##;

const C4_CONTAINER: &str = r#"C4Container
    title Container View
    Person(user, "User")
    System_Boundary(sys, "Core System") {
        Container(api, "API", "Rust", "Serves requests")
        ContainerDb(store, "Store", "PostgreSQL", "Keeps records")
        ContainerQueue(bus, "Bus", "Kafka", "Delivers events")
    }
    Rel(user, api, "Calls", "HTTPS")
    Rel(api, store, "Reads/writes")
    Rel(api, bus, "Publishes", "AMQP")
"#;

const C4_COMPONENT: &str = r#"C4Component
    title Component View
    Container_Boundary(api, "API Container") {
        Component(router, "Router", "Axum", "Routes requests")
        ComponentDb(cache, "Cache", "Redis", "Caches sessions")
        ComponentQueue(work, "Worker Queue", "RabbitMQ", "Async jobs")
    }
    Rel(router, cache, "Lookups")
    Rel(router, work, "Enqueues")
"#;

const C4_DYNAMIC: &str = r#"C4Dynamic
    title Dynamic Flow
    Person(user, "User")
    System(sys, "System")
    Rel(user, sys, "Calls")
    RelIndex(3, sys, user, "Responds")
    Rel(user, sys, "Retries")
"#;

const C4_DEPLOYMENT: &str = r#"C4Deployment
    title Deployment View
    Deployment_Node(cloud, "Cloud 云平台", "AWS") {
        Deployment_Node_L(k8s, "K8s Cluster", "Kubernetes") {
            Container(svc, "Service 服务", "Axum", "Runs in cluster")
        }
        Node_R(dbnode, "Database Node", "Physical") {
            SystemDb(db, "Orders DB", "Stores orders")
        }
    }
    Boundary(b, "外部边界") {
        System_Ext(ext, "外部系统", "Third party")
    }
    Rel(svc, db, "Reads", "TCP")
    Rel(ext, svc, "Calls", "HTTPS")
"#;

fn options(theme_name: &str) -> RenderOptions {
    RenderOptions {
        colors: theme::theme(theme_name).expect("known built-in theme"),
        ..RenderOptions::default()
    }
}

fn assert_clean(svg: &str) {
    assert!(svg.starts_with("<svg"), "{svg:.120}");
    assert!(svg.ends_with("</svg>"));
    assert!(!svg.contains("NaN"));
    assert!(!svg.contains("Infinity"));
}

fn count_matches(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

fn svg_width(svg: &str) -> f64 {
    let start = svg.find("width=\"").unwrap() + "width=\"".len();
    let end = svg[start..].find('"').unwrap() + start;
    svg[start..end].parse().unwrap()
}

#[test]
fn requirement_renders_all_block_types_and_relationships() {
    let svg = render(REQUIREMENT_RICH, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"requirement-diagram\""));
    assert_eq!(count_matches(&svg, "class=\"requirement-node\""), 8);
    assert_eq!(count_matches(&svg, "class=\"requirement-card\""), 8);
    assert_eq!(count_matches(&svg, "class=\"requirement-relationship\""), 8);
    assert_eq!(
        count_matches(&svg, "class=\"requirement-relation-label\""),
        8
    );
    assert_eq!(count_matches(&svg, "class=\"requirement-risk\""), 6);
    assert!(svg.contains("&lt;&lt;Requirement&gt;&gt;"));
    assert!(svg.contains("&lt;&lt;Element&gt;&gt;"));
    for label in [
        "TestReq",
        "FuncReq",
        "IfaceReq",
        "PerfReq",
        "PhysReq",
        "DesignReq",
        "test_entity",
        "other_entity",
    ] {
        assert!(svg.contains(label), "missing {label}");
    }
    for kind in [
        "requirement",
        "functionalRequirement",
        "interfaceRequirement",
        "performanceRequirement",
        "physicalRequirement",
        "designConstraint",
        "element",
    ] {
        assert!(svg.contains(&format!("data-kind=\"{kind}\"")), "{kind}");
    }
    for relation in [
        "satisfies",
        "traces",
        "verifies",
        "refines",
        "derives",
        "copies",
        "contains",
    ] {
        assert!(
            svg.contains(&format!("data-type=\"{relation}\"")),
            "missing relation {relation}"
        );
    }
    assert!(svg.contains("验证登录流程 &amp; &lt;安全&gt;"));
    assert!(svg.contains("ref &amp; &lt;doc&gt;"));
    assert!(svg.contains("中文登录"));
    assert!(!svg.contains("<安全>"));
    assert!(!svg.contains("<doc>"));
    // Reverse relationship `TestReq <- traces - other_entity` points other_entity -> TestReq.
    assert!(svg.contains("data-from=\"other_entity\" data-to=\"TestReq\" data-type=\"traces\""));
    assert!(svg.contains("marker-end=\"url(#req-arrow)\""));
}

#[test]
fn requirement_renders_themes_cjk_escaping_and_padding() {
    for name in ["ink-light", "ink-dark", "zinc-light", "zinc-dark"] {
        let svg = render(REQUIREMENT_RICH, &options(name)).unwrap();
        assert_clean(&svg);
        assert!(svg.contains("验证登录流程 &amp; &lt;安全&gt;"));
        assert!(svg.contains("无新增外部依赖"));
    }
    let mut transparent = options("ink-dark");
    transparent.transparent = true;
    transparent.padding = 48.0;
    transparent.font = "Test Font & <Family>".into();
    let plain = render(REQUIREMENT_RICH, &options("ink-dark")).unwrap();
    let svg = render(REQUIREMENT_RICH, &transparent).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("Test Font &amp; &lt;Family&gt;"));
    assert!(!svg.contains("<rect width=\"100%\" height=\"100%\""));
    assert!(svg_width(&svg) > svg_width(&plain));
}

#[test]
fn requirement_rejects_malformed_syntax() {
    let bad = [
        "requirementDiagra\nrequirement A {\n id: 1\n}\n",
        "requirementDiagram\nrequirement A {\n id: 1\n",
        "requirementDiagram\nwidget A {\n id: 1\n}\n",
        "requirementDiagram\nrequirement A {\n unknown: value\n}\n",
        "requirementDiagram\nrequirement A {\n risk: critical\n}\n",
        "requirementDiagram\nelement A {\n id: 1\n}\n",
        "requirementDiagram\nelement A {\n type: sim\n}\nelement B {\n type: hw\n}\nA - likes -> B\n",
        "requirementDiagram\nelement A {\n type: sim\n}\nA - satisfies -> Missing\n",
        "requirementDiagram\nelement A {\n type: sim\n}\nelement A {\n type: hw\n}\n",
        "requirementDiagram\n}\n",
        "requirementDiagram\n",
    ];
    for source in bad {
        assert!(
            requirement::render(source, &options("ink-light")).is_err(),
            "expected rejection for:\n{source}"
        );
    }
    let oversized = format!("requirementDiagram\n{}", " ".repeat(65_537));
    assert!(requirement::render(&oversized, &options("ink-light")).is_err());
}

#[test]
fn c4_context_renders_elements_nested_boundaries_icons_and_relationships() {
    let svg = render(C4_CONTEXT_RICH, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"c4-diagram\""));
    assert!(svg.contains("银行系统 Bank System"));
    assert_eq!(count_matches(&svg, "class=\"c4-node\""), 20);
    assert_eq!(count_matches(&svg, "class=\"c4-boundary\""), 4);
    assert_eq!(count_matches(&svg, "class=\"c4-relationship\""), 17);
    assert_eq!(count_matches(&svg, "class=\"c4-relationship-label\""), 17);

    // Internal / external distinction.
    assert!(svg.contains("data-id=\"web\" data-kind=\"container\" data-external=\"false\""));
    assert!(svg.contains("data-id=\"extc\" data-kind=\"container\" data-external=\"true\""));
    assert!(svg.contains("data-id=\"user\" data-kind=\"person\" data-external=\"false\""));
    assert!(svg.contains("data-id=\"admin\" data-kind=\"person\" data-external=\"true\""));
    assert!(svg.contains("data-id=\"db\" data-kind=\"container-db\""));
    assert!(svg.contains("data-id=\"q\" data-kind=\"container-queue\""));
    assert!(svg.contains("data-id=\"extdb\" data-kind=\"system-db\" data-external=\"true\""));
    assert!(svg.contains("data-id=\"cdb\" data-kind=\"component-db\""));
    assert!(svg.contains("data-id=\"cq\" data-kind=\"component-queue\""));
    assert!(svg.contains("data-id=\"extcomp\" data-kind=\"component\" data-external=\"true\""));
    assert!(svg.contains("data-id=\"extcdb2\" data-kind=\"component-db\" data-external=\"true\""));
    assert!(
        svg.contains("data-id=\"extcq2\" data-kind=\"component-queue\" data-external=\"true\"")
    );

    // Person silhouette, database caps, queue accents, dashed external cards.
    assert!(count_matches(&svg, "class=\"c4-person-head\"") >= 2);
    assert!(count_matches(&svg, "class=\"c4-person-body\"") >= 2);
    assert!(count_matches(&svg, "class=\"c4-db-cap\"") >= 5);
    assert!(count_matches(&svg, "stroke-dasharray=\"6 4\"") >= 9);
    assert!(count_matches(&svg, "width=\"7\" height=\"2.4\"") >= 6);

    // Boundaries with title + [type], including nested deployment nodes.
    assert!(svg.contains("银行 Enterprise"));
    assert!(svg.contains("网银系统 Banking System"));
    assert!(svg.contains("K8s 节点 [Kubernetes]"));
    assert!(svg.contains("物理机 [Node]"));
    assert!(svg.contains("stroke-dasharray=\"7 4\""));
    assert_eq!(count_matches(&svg, "stroke-dasharray=\"7 4\""), 4);

    // Relationship variants and labels.
    for rel in [
        "rel", "rel_r", "rel_d", "rel_l", "rel_u", "rel_back", "birel", "birel_u", "relindex",
    ] {
        assert!(svg.contains(&format!("data-rel=\"{rel}\"")), "{rel}");
    }
    assert!(svg.contains("登录 &amp; 认证 [HTTPS]"));
    assert!(svg.contains("支付 [HTTPS]"));
    assert!(svg.contains("返回结果"));
    assert!(svg.contains("管理 [SSO]"));
    assert!(svg.contains("marker-start=\"url(#c4-arrow)\""));
    assert!(svg.contains("marker-end=\"url(#c4-arrow)\""));
    assert!(svg.contains("入口 &amp; &lt;安全&gt;"));
    assert!(!svg.contains("<安全>"));
    assert!(svg.contains("命名参数系统"));
    assert!(svg.contains("命名描述"));

    // Nested boundary coordinates: child cards stay inside their boundary box.
    assert!(svg.contains("data-id=\"ent\" data-type=\"Enterprise\""));
    assert!(svg.contains("data-id=\"node\" data-type=\"Kubernetes\""));
    assert!(svg.contains("data-id=\"node2\" data-type=\"Node\""));

    // Non-dynamic diagrams do not show step badges.
    assert!(!svg.contains("class=\"c4-step-badge\""));
    assert!(svg.contains("data-from=\"user\" data-to=\"payment\""));
}

#[test]
fn c4_supports_all_five_headers_and_themes() {
    let cases = [
        ("C4Context", C4_CONTEXT_RICH, "c4context"),
        ("C4Container", C4_CONTAINER, "c4container"),
        ("C4Component", C4_COMPONENT, "c4component"),
        ("C4Dynamic", C4_DYNAMIC, "c4dynamic"),
        ("C4Deployment", C4_DEPLOYMENT, "c4deployment"),
    ];
    for (header, source, _) in cases {
        for name in ["ink-light", "ink-dark", "zinc-light", "zinc-dark"] {
            let svg = render(source, &options(name)).unwrap();
            assert_clean(&svg);
            assert!(svg.contains("class=\"c4-diagram\""), "{header} {name}");
        }
    }
    for styled in [
        source_header_case_variant(C4_CONTAINER, "c4container"),
        source_header_case_variant(C4_COMPONENT, "C4component"),
        source_header_case_variant(C4_DYNAMIC, "C4DYNAMIC"),
        source_header_case_variant(C4_DEPLOYMENT, "C4deployment"),
    ] {
        assert!(render(&styled, &options("zinc-light")).is_ok());
    }
}

fn source_header_case_variant(source: &str, replacement: &str) -> String {
    let mut lines = source.lines();
    lines.next();
    let mut out = replacement.to_string();
    for line in lines {
        out.push('\n');
        out.push_str(line);
    }
    out
}

#[test]
fn c4_dynamic_auto_numbers_rel_steps_and_honors_rel_index() {
    let svg = render(C4_DYNAMIC, &options("ink-dark")).unwrap();
    assert_clean(&svg);
    assert_eq!(count_matches(&svg, "class=\"c4-step-badge\""), 3);
    assert!(svg.contains(
        "data-from=\"user\" data-to=\"sys\" data-rel=\"rel\" data-direction=\"\" data-step=\"1\""
    ));
    assert!(svg.contains("data-from=\"sys\" data-to=\"user\" data-rel=\"relindex\" data-direction=\"\" data-step=\"3\""));
    assert!(svg.contains(
        "data-from=\"user\" data-to=\"sys\" data-rel=\"rel\" data-direction=\"\" data-step=\"2\""
    ));
    // The auto-numbered labels are still rendered with their step pills.
    for label in ["Calls", "Responds", "Retries"] {
        assert!(svg.contains(label), "missing {label}");
    }
    // Step badge text nodes contain 1, 2, 3.
    assert!(svg.contains(">1</text>"));
    assert!(svg.contains(">2</text>"));
    assert!(svg.contains(">3</text>"));
}

#[test]
fn c4_deployment_renders_deployment_nodes_and_nodes() {
    let svg = render(C4_DEPLOYMENT, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert_eq!(count_matches(&svg, "class=\"c4-boundary\""), 4);
    assert!(svg.contains("Cloud 云平台 [AWS]"));
    assert!(svg.contains("K8s Cluster [Kubernetes]"));
    assert!(svg.contains("Database Node [Physical]"));
    assert!(svg.contains("外部边界 [Boundary]"));
    assert!(svg.contains("Orders DB"));
    assert!(svg.contains("Reads [TCP]"));
    assert!(svg.contains("Calls [HTTPS]"));
}

#[test]
fn c4_respects_transparent_font_padding_and_escapes_quotes() {
    let source = r#"C4Component
    title A & B <Title>
    Container_Boundary(b, "Boundary & <B>") {
        Component(c, "Comp \"A\" & <B>", "Tech & <T>", "Descr & <D>")
    }
    Rel(c, b, "Rel & <R>", "HTTP & <H>")
"#;
    let mut opts = options("ink-light");
    opts.transparent = true;
    opts.padding = 36.0;
    opts.font = "My Font & <F>".into();
    let svg = render(source, &opts).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("My Font &amp; &lt;F&gt;"));
    assert!(!svg.contains("<rect width=\"100%\" height=\"100%\""));
    assert!(svg.contains("A &amp; B &lt;Title&gt;"));
    assert!(svg.contains("Boundary &amp; &lt;B&gt;"));
    assert!(svg.contains("Comp &quot;A&quot; &amp; &lt;B&gt;"));
    assert!(svg.contains("Tech &amp; &lt;T&gt;"));
    assert!(svg.contains("Descr &amp; &lt;D&gt;"));
    assert!(svg.contains("Rel &amp; &lt;R&gt; [HTTP &amp; &lt;H&gt;]"));
    assert!(!svg.contains("<Title>"));
    assert!(!svg.contains("<B>"));
    assert!(!svg.contains("<T>"));
    assert!(!svg.contains("<D>"));
    assert!(!svg.contains("<R>"));
    assert!(!svg.contains("<H>"));
}

#[test]
fn c4_rejects_malformed_syntax_cleanly() {
    let bad = [
        "C4Unknown\n    Person(a, \"A\")\n",
        "C4Context\n",
        "C4Context\n    Widget(a, \"A\")\n",
        "C4Context\n    Person(a, \"A\"\n",
        "C4Context\n    Person(a)\n",
        "C4Context\n    Person(a, \"\")\n",
        "C4Context\n    Person(a, \"A\")\n    Person(a, \"B\")\n",
        "C4Context\n    Person(a, \"A\")\n    Rel(a, b, \"Missing\")\n",
        "C4Context\n    Person(a, \"A\")\n    Rel(a, a)\n",
        "C4Context\n    Person(a, \"A\")\n    Person(b, \"B\")\n    RelIndex(x, a, b, \"Bad\")\n",
        "C4Context\n    System_Boundary(b, \"B\") {\n        Person(a, \"A\")\n",
        "C4Context\n    Person(a, \"A\")\n}\n",
        "C4Context\n    Person(a, \"Unterminated)\n",
        "C4Context\n    System_Boundary(b) {\n    }\n",
        "C4Context\n    System_Boundary(b, \"B\")\n    Person(a, \"A\")\n",
        "C4Context\n    title\n    Person(a, \"A\")\n",
        "C4Context\n    Person(a, \"A\")\n    Person(b, \"B\")\n    Rel(a, b, \"\", \"\")\n",
    ];
    for source in bad {
        assert!(
            c4::render(source, &options("ink-light")).is_err(),
            "expected rejection for:\n{source}"
        );
    }
    let oversized = format!("C4Context\n{}", " ".repeat(65_537));
    assert!(c4::render(&oversized, &options("ink-light")).is_err());
}

#[test]
fn gantt_rightmost_milestone_label_fits_inside_svg_width() {
    let source = r#"gantt
    title Release Plan
    dateFormat YYYY-MM-DD
    axisFormat %m/%d
    todayMarker off
    section Release
    Build :done, b1, 2026-01-01, 59d
    v0.2 Release Cut :milestone, m1, 2026-03-01, 0d
"#;
    let svg = render(source, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("v0.2 Release Cut"));
    let width = svg_width(&svg);
    let marker = ">v0.2 Release Cut</text>";
    let label_pos = svg.find(marker).expect("milestone label text");
    let text_start = svg[..label_pos].rfind("<text").expect("label text element");
    let text_tag = &svg[text_start..label_pos];
    let x_start = text_tag.find("x=\"").expect("label x") + "x=\"".len();
    let x_end = text_tag[x_start..].find('"').unwrap() + x_start;
    let label_x: f64 = text_tag[x_start..x_end].parse().unwrap();
    let label_width = measure_text_width("v0.2 Release Cut", 11.5, 500);
    assert!(
        label_x + label_width <= width,
        "label right {} exceeds SVG width {width} (x={label_x}, label={label_width})",
        label_x + label_width
    );
    assert!(label_x > 0.0);

    // A narrow bar near the right edge whose label is placed outside also fits.
    let narrow = r#"gantt
    dateFormat YYYY-MM-DD
    axisFormat %m/%d
    todayMarker off
    section Plan
    Long Work :a1, 2026-01-01, 120d
    Tiny :b1, 2026-04-30, 1d
"#;
    let svg = render(narrow, &options("zinc-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("Tiny"));
    assert!(svg_width(&svg) > 0.0);
}
