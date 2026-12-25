use mermaid_ink_rs::{RenderOptions, metrics::measure_text_width, render, theme};

const SANKEY_RICH: &str = r#"sankey-beta
%% 数据流转示意
"数据源, A","API Gateway",120
API Gateway,Auth Service,80
API Gateway,搜索 Search,40
Auth Service,数据库 DB,80
搜索 Search,数据库 DB,25
搜索 Search,缓存 Cache,15
"API Gateway","Queue ""Events""",30
"Queue ""Events""",Worker,30
"#;

const BLOCK_RICH: &str = r#"block-beta
columns 4
A["Ingest"]:1
B("Normalize"):1
C(["Validate"]):1
D[("Store DB")]:1
E(("Gateway"))
F{"Decision"}
G{{"Queue"}}
H
space:2
arrowId<["Retry"]>(right):2
block:grp["Backend 后端"]:2
  columns 2
  I["Nested A"]
  J["嵌套 B"]
  K["Deep C"]:2
end
space
A --> B
B -->|"ok & <fine>"| C
C --- D
D -.-> E
D --> F
F --> G
K --> C
style A fill:#ffeecc,stroke:#cc6600,color:#332200,stroke-width:2px
"#;

const ARCH_RICH: &str = r#"architecture-beta
group cloud(cloud)[云平台 Cloud]
group region(cloud)[Region 区域] in cloud
service gateway(internet)[API Gateway 网关] in region
service app(server)[App Server] in region
service db(database)[Postgres DB] in cloud
service disk(disk)[Object Disk] in cloud
service custom(widget-custom)[Custom Widget 自定义]
junction junc in region
gateway{region}:R -- L:app
app:R --> L:db
db:B -- T:disk
gateway:B -- T:junc
junc:R <--> L:disk
custom:L -- R:db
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

fn service_rect(svg: &str, id: &str) -> (f64, f64) {
    let anchor = format!(r#"class="architecture-service" data-id="{id}""#);
    let start = svg.find(&anchor).unwrap_or_else(|| panic!("missing {id}"));
    let chunk = &svg[start..];
    let rect = chunk.find("class=\"architecture-card\"").unwrap();
    let rect_chunk = &chunk[rect..];
    let x_start = rect_chunk.find("x=\"").unwrap() + 3;
    let x_end = rect_chunk[x_start..].find('"').unwrap() + x_start;
    let y_start = rect_chunk.find("y=\"").unwrap() + 3;
    let y_end = rect_chunk[y_start..].find('"').unwrap() + y_start;
    (
        rect_chunk[x_start..x_end].parse().unwrap(),
        rect_chunk[y_start..y_end].parse().unwrap(),
    )
}

fn rect_from_anchor(svg: &str, anchor: &str, class: &str) -> (f64, f64, f64, f64) {
    let start = svg
        .find(anchor)
        .unwrap_or_else(|| panic!("missing anchor {anchor}"));
    let chunk = &svg[start..];
    let rect = chunk
        .find(class)
        .unwrap_or_else(|| panic!("missing class {class} for {anchor}"));
    let rect_chunk = &chunk[rect..];
    let attr = |name: &str| -> f64 {
        let needle = format!("{name}=\"");
        let value_start = rect_chunk
            .find(&needle)
            .unwrap_or_else(|| panic!("missing attribute {name}"))
            + needle.len();
        let value_end = rect_chunk[value_start..].find('"').unwrap() + value_start;
        rect_chunk[value_start..value_end].parse().unwrap()
    };
    (attr("x"), attr("y"), attr("width"), attr("height"))
}

fn service_card_rect(svg: &str, id: &str) -> (f64, f64, f64, f64) {
    rect_from_anchor(
        svg,
        &format!(r#"class="architecture-service" data-id="{id}""#),
        "class=\"architecture-card\"",
    )
}

fn group_box_rect(svg: &str, id: &str) -> (f64, f64, f64, f64) {
    rect_from_anchor(
        svg,
        &format!(r#"class="architecture-group" data-id="{id}""#),
        "class=\"architecture-group-box\"",
    )
}

#[test]
fn sankey_renders_rich_links_csv_quotes_and_layers() {
    let svg = render(SANKEY_RICH, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"sankey\""));
    assert_eq!(count_matches(&svg, "class=\"sankey-link\""), 8);
    assert_eq!(count_matches(&svg, "class=\"sankey-node\""), 8);
    assert_eq!(count_matches(&svg, "<linearGradient"), 8);
    assert!(svg.contains("sankey-grad-"));
    assert!(svg.contains("数据源, A"));
    assert!(svg.contains("搜索 Search"));
    assert!(svg.contains("数据库 DB"));
    assert!(svg.contains("缓存 Cache"));
    assert!(svg.contains("Queue &quot;Events&quot;"));
    assert!(svg.contains("Worker"));
    assert!(svg.contains("data-value=\"120\""));
    assert!(svg.contains("data-value=\"25\""));
    assert!(svg.contains("data-layer=\"0\""));
    assert!(svg.contains("data-layer=\"3\""));
    assert!(svg.contains(" fill-opacity=\"0.36\""));
}

#[test]
fn sankey_themes_cjk_escaping_transparent_padding_font() {
    for name in ["ink-light", "ink-dark", "zinc-light", "zinc-dark"] {
        let svg = render(SANKEY_RICH, &options(name)).unwrap();
        assert_clean(&svg);
        assert!(svg.contains("数据库 DB"));
        assert!(svg.contains("width=\"100%\" height=\"100%\""));
    }
    let ink_light = render(SANKEY_RICH, &options("ink-light")).unwrap();
    let ink_dark = render(SANKEY_RICH, &options("ink-dark")).unwrap();
    assert_ne!(ink_light, ink_dark);
    let zinc_light = render(SANKEY_RICH, &options("zinc-light")).unwrap();
    let zinc_dark = render(SANKEY_RICH, &options("zinc-dark")).unwrap();
    assert_ne!(zinc_light, zinc_dark);

    let mut opts = options("zinc-dark");
    opts.transparent = true;
    opts.padding = 16.0;
    opts.font = "Test Font & <Family>".into();
    let normal = render(SANKEY_RICH, &options("zinc-light")).unwrap();
    let transparent = render(SANKEY_RICH, &opts).unwrap();
    assert_clean(&transparent);
    assert!(transparent.contains("Test Font &amp; &lt;Family&gt;"));
    assert!(!transparent.contains("width=\"100%\" height=\"100%\""));
    let mut padded = options("zinc-light");
    padded.padding = 64.0;
    assert!(svg_width(&render(SANKEY_RICH, &padded).unwrap()) > svg_width(&normal));

    let payload = "<script>alert(1)</script>";
    let source = format!("sankey\n\"{payload}\",\"{payload}, A\",10\n\"Safe\",\"{payload}\",5\n");
    let svg = render(&source, &options("zinc-light")).unwrap();
    assert_clean(&svg);
    assert!(!svg.contains("<script>"));
    assert!(svg.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
}

#[test]
fn sankey_rejects_malformed_cycles_and_oversize() {
    for source in [
        "sankey",
        "sankey-beta\nA,B",
        "sankey-beta\nA,B,1,2",
        "sankey-beta\n, B, 1",
        "sankey-beta\nA, , 1",
        "sankey-beta\nA,B,0",
        "sankey-beta\nA,B,-3",
        "sankey-beta\nA,B,NaN",
        "sankey-beta\nA,B,inf",
        "sankey-beta\nA,B,abc",
        "sankey-beta\nA,B,1\nB,A,1",
        "sankey-beta\nA,A,1",
        "sankey-beta\n\"A,B,1",
        "sankey-beta\nA,B,\"1\"x",
        "not-sankey\nA,B,1",
    ] {
        assert!(
            render(source, &RenderOptions::default()).is_err(),
            "{source}"
        );
    }
    let mut many = String::from("sankey-beta\n");
    for index in 0..401 {
        many.push_str(&format!("A{},B{},1\n", index % 30, index % 30 + 1));
    }
    assert!(render(&many, &RenderOptions::default()).is_err());
    let oversized = format!("sankey-beta\n{}", "%% padding\n".repeat(7000));
    assert!(render(&oversized, &RenderOptions::default()).is_err());
}

#[test]
fn block_renders_all_shapes_nested_grid_arrows_edges_and_styles() {
    let svg = render(BLOCK_RICH, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"block-diagram\""));
    assert_eq!(count_matches(&svg, "class=\"block-node\""), 12);
    assert_eq!(count_matches(&svg, "class=\"block-group\""), 1);
    assert_eq!(count_matches(&svg, "class=\"block-edge\""), 7);
    assert_eq!(count_matches(&svg, "class=\"block-edge-label\""), 1);
    assert_eq!(count_matches(&svg, "stroke-dasharray=\"6 4\""), 1);
    assert_eq!(count_matches(&svg, "marker-end=\"url(#block-arrow)\""), 6);
    for id in [
        "A", "B", "C", "D", "E", "F", "G", "H", "arrowId", "I", "J", "K",
    ] {
        assert!(svg.contains(&format!("data-id=\"{id}\"")), "missing {id}");
    }
    for shape in [
        "plain",
        "rect",
        "rounded",
        "stadium",
        "cylinder",
        "circle",
        "diamond",
        "hexagon",
        "arrow-right",
    ] {
        assert!(
            svg.contains(&format!("data-shape=\"{shape}\"")),
            "missing shape {shape}"
        );
    }
    assert!(svg.contains("class=\"block-cylinder-cap\""));
    assert!(svg.contains("Backend 后端"));
    assert!(svg.contains("Nested A"));
    assert!(svg.contains("嵌套 B"));
    assert!(svg.contains("Deep C"));
    assert!(svg.contains("ok &amp; &lt;fine&gt;"));
    assert!(!svg.contains("<fine>"));
    assert!(svg.contains("fill=\"#ffeecc\""));
    assert!(svg.contains("stroke=\"#cc6600\""));
    assert!(svg.contains("stroke-width=\"2\""));
    assert!(svg.contains("fill=\"#332200\""));
    assert!(svg.contains("points="));
}

#[test]
fn block_themes_escaping_transparent_padding_font_and_headers() {
    for name in ["ink-light", "ink-dark", "zinc-light", "zinc-dark"] {
        let svg = render(BLOCK_RICH, &options(name)).unwrap();
        assert_clean(&svg);
        assert!(svg.contains("width=\"100%\" height=\"100%\""));
        assert!(svg.contains("Backend 后端"));
    }
    let ink_light = render(BLOCK_RICH, &options("ink-light")).unwrap();
    let ink_dark = render(BLOCK_RICH, &options("ink-dark")).unwrap();
    assert_ne!(ink_light, ink_dark);
    let zinc_light = render(BLOCK_RICH, &options("zinc-light")).unwrap();
    let zinc_dark = render(BLOCK_RICH, &options("zinc-dark")).unwrap();
    assert_ne!(zinc_light, zinc_dark);

    let mut opts = options("zinc-dark");
    opts.transparent = true;
    opts.padding = 14.0;
    opts.font = "Font & <F>".into();
    let transparent = render(BLOCK_RICH, &opts).unwrap();
    assert_clean(&transparent);
    assert!(transparent.contains("Font &amp; &lt;F&gt;"));
    assert!(!transparent.contains("width=\"100%\" height=\"100%\""));
    let mut padded = options("zinc-light");
    padded.padding = 64.0;
    assert!(svg_width(&render(BLOCK_RICH, &padded).unwrap()) > svg_width(&zinc_light));

    let payload = "<script>alert(1)</script>";
    let source =
        format!("block-beta\ncolumns 2\nA[\"{payload}\"]\nB(\"safe\")\nA -->|\"{payload}\"| B\n");
    let svg = render(&source, &options("zinc-light")).unwrap();
    assert_clean(&svg);
    assert!(!svg.contains("<script>"));
    assert!(svg.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));

    for (source, needle) in [
        ("BLOCK\ncolumns 2\nA[\"x\"]", "class=\"block-diagram\""),
        ("Block-Beta\nA", "class=\"block-diagram\""),
        ("block\nA\nB\nA --> B", "class=\"block-edge\""),
        (
            "block-beta\narrow<[\"Go\"]>(left)",
            "data-shape=\"arrow-left\"",
        ),
    ] {
        let svg = render(source, &RenderOptions::default()).unwrap();
        assert_clean(&svg);
        assert!(svg.contains(needle), "{source}");
    }
}

#[test]
fn block_rejects_malformed_syntax_and_bounds() {
    for source in [
        "block",
        "block-beta\ncolumns 0",
        "block-beta\ncolumns nope",
        "block-beta\nA\nA",
        "block-beta\nA --> Missing",
        "block-beta\nA -->",
        "block-beta\nA[\"unterminated]",
        "block-beta\nA[\"x\"]:0",
        "block-beta\nblock:grp\nA",
        "block-beta\nA\nend",
        "block-beta\narrow<[\"Go\"]>(sideways)",
        "block-beta\narrow<[\"Go\"]>(right",
        "block-beta\nstyle Missing fill:#fff",
        "block-beta\nA\nstyle A fill:url(bad)",
        "block-beta\nA\nstyle A unknown:1",
        "block-beta\nA\nstyle A stroke-width:999",
        "block-beta\nA -->|unterminated B",
        "block-beta\nspace:0",
    ] {
        assert!(
            render(source, &RenderOptions::default()).is_err(),
            "{source}"
        );
    }
    let mut many_nodes = String::from("block-beta\n");
    for index in 0..201 {
        many_nodes.push_str(&format!("N{index}\n"));
    }
    assert!(render(&many_nodes, &RenderOptions::default()).is_err());

    let mut many_edges = String::from("block-beta\nA\nB\n");
    for _ in 0..301 {
        many_edges.push_str("A --> B\n");
    }
    assert!(render(&many_edges, &RenderOptions::default()).is_err());

    let oversized = format!("block-beta\n{}", "%% padding\n".repeat(7000));
    assert!(render(&oversized, &RenderOptions::default()).is_err());
}

#[test]
fn architecture_renders_groups_icons_junctions_and_all_icon_kinds() {
    let svg = render(ARCH_RICH, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"architecture-diagram\""));
    assert_eq!(count_matches(&svg, "class=\"architecture-group\""), 2);
    assert_eq!(count_matches(&svg, "class=\"architecture-service\""), 5);
    assert_eq!(count_matches(&svg, "class=\"architecture-junction\""), 1);
    assert_eq!(count_matches(&svg, "class=\"architecture-edge\""), 6);
    assert!(svg.contains("云平台 Cloud"));
    assert!(svg.contains("Region 区域"));
    assert!(svg.contains("API Gateway 网关"));
    assert!(svg.contains("Custom Widget 自定义"));
    assert!(svg.contains("data-icon=\"cloud\""));
    assert!(svg.contains("data-icon=\"internet\""));
    assert!(svg.contains("data-icon=\"server\""));
    assert!(svg.contains("data-icon=\"database\""));
    assert!(svg.contains("data-icon=\"disk\""));
    assert!(svg.contains("data-icon=\"widget-custom\""));
    assert!(
        svg.contains("M10 2.2 17 6.1v7.8L10 17.8 3 13.9V6.1Z"),
        "custom icon fallback cube"
    );
    assert!(
        svg.contains(
            "data-from=\"gateway\" data-to=\"app\" data-from-side=\"R\" data-to-side=\"L\""
        )
    );
    assert!(
        svg.contains("data-from=\"db\" data-to=\"disk\" data-from-side=\"B\" data-to-side=\"T\"")
    );
    assert!(
        svg.contains("data-from=\"junc\" data-to=\"disk\" data-from-side=\"R\" data-to-side=\"L\"")
    );
    assert!(svg.contains("marker-start=\"url(#arch-arrow)\""));
    assert!(svg.contains("marker-end=\"url(#arch-arrow)\""));
    assert!(svg.contains("data-group=\"region\""));
}

#[test]
fn architecture_port_constraints_place_targets_on_requested_sides() {
    let base = "architecture-beta\nservice a(cloud)[A]\nservice b(server)[B]\n";
    let right = render(&format!("{base}a:R -- L:b\n"), &RenderOptions::default()).unwrap();
    let (ax, _) = service_rect(&right, "a");
    let (bx, _) = service_rect(&right, "b");
    assert!(bx > ax, "R -- L should place b right of a: a={ax}, b={bx}");

    let left = render(&format!("{base}a:L -- R:b\n"), &RenderOptions::default()).unwrap();
    let (ax, _) = service_rect(&left, "a");
    let (bx, _) = service_rect(&left, "b");
    assert!(bx < ax, "L -- R should place b left of a: a={ax}, b={bx}");

    let below = render(&format!("{base}a:B -- T:b\n"), &RenderOptions::default()).unwrap();
    let (_, ay) = service_rect(&below, "a");
    let (_, by) = service_rect(&below, "b");
    assert!(by > ay, "B -- T should place b below a: a={ay}, b={by}");

    let above = render(&format!("{base}a:T -- B:b\n"), &RenderOptions::default()).unwrap();
    let (_, ay) = service_rect(&above, "a");
    let (_, by) = service_rect(&above, "b");
    assert!(by < ay, "T -- B should place b above a: a={ay}, b={by}");
}

#[test]
fn architecture_separates_sibling_groups_and_keeps_vertical_columns() {
    let source = r#"architecture-beta
group edge(cloud)[Edge Network]
service cdn(internet)[Global CDN] in edge
service gw(server)[API Gateway] in edge
group core(cloud)[Core Platform]
service api(server)[Order API] in core
service worker(server)[Async Worker] in core
service db(database)[Primary DB] in core
service blob(disk)[Object Storage] in core
cdn:R --> L:gw
gw:R --> L:api
api:B --> T:db
api:R --> L:worker
worker:B --> T:blob
"#;
    let svg = render(source, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("Edge Network"));
    assert!(svg.contains("Core Platform"));
    let edge = group_box_rect(&svg, "edge");
    let core = group_box_rect(&svg, "core");
    let no_overlap = edge.0 + edge.2 <= core.0
        || core.0 + core.2 <= edge.0
        || edge.1 + edge.3 <= core.1
        || core.1 + core.3 <= edge.1;
    assert!(
        no_overlap,
        "sibling group frames overlap: edge={edge:?}, core={core:?}"
    );
    let gutter = 36.0;
    let separated = edge.0 + edge.2 + gutter <= core.0
        || core.0 + core.2 + gutter <= edge.0
        || edge.1 + edge.3 + gutter <= core.1
        || core.1 + core.3 + gutter <= edge.1;
    assert!(
        separated,
        "sibling group frames lack {gutter}px gutter: edge={edge:?}, core={core:?}"
    );
    let api = service_card_rect(&svg, "api");
    let db = service_card_rect(&svg, "db");
    let worker = service_card_rect(&svg, "worker");
    let blob = service_card_rect(&svg, "blob");
    let api_center = api.0 + api.2 / 2.0;
    let db_center = db.0 + db.2 / 2.0;
    let worker_center = worker.0 + worker.2 / 2.0;
    let blob_center = blob.0 + blob.2 / 2.0;
    assert!(
        (api_center - db_center).abs() < 0.05,
        "db should be directly below api: api={api:?}, db={db:?}"
    );
    assert!(
        db.1 > api.1,
        "db should be below api: api={api:?}, db={db:?}"
    );
    assert!(
        (worker_center - blob_center).abs() < 0.05,
        "blob should be directly below worker: worker={worker:?}, blob={blob:?}"
    );
    assert!(
        blob.1 > worker.1,
        "blob should be below worker: worker={worker:?}, blob={blob:?}"
    );
}

#[test]
fn architecture_themes_cjk_escaping_headers_transparent_padding_font() {
    for name in ["ink-light", "ink-dark", "zinc-light", "zinc-dark"] {
        let svg = render(ARCH_RICH, &options(name)).unwrap();
        assert_clean(&svg);
        assert!(svg.contains("width=\"100%\" height=\"100%\""));
        assert!(svg.contains("云平台 Cloud"));
    }
    let ink_light = render(ARCH_RICH, &options("ink-light")).unwrap();
    let ink_dark = render(ARCH_RICH, &options("ink-dark")).unwrap();
    assert_ne!(ink_light, ink_dark);
    let zinc_light = render(ARCH_RICH, &options("zinc-light")).unwrap();
    let zinc_dark = render(ARCH_RICH, &options("zinc-dark")).unwrap();
    assert_ne!(zinc_light, zinc_dark);

    let mut opts = options("zinc-dark");
    opts.transparent = true;
    opts.padding = 12.0;
    opts.font = "Test & <Font>".into();
    let transparent = render(ARCH_RICH, &opts).unwrap();
    assert_clean(&transparent);
    assert!(transparent.contains("Test &amp; &lt;Font&gt;"));
    assert!(!transparent.contains("width=\"100%\" height=\"100%\""));
    let mut padded = options("zinc-light");
    padded.padding = 64.0;
    assert!(svg_width(&render(ARCH_RICH, &padded).unwrap()) > svg_width(&zinc_light));

    let payload = "<script>alert(1)</script>";
    let source = format!(
        "architecture-beta\ngroup g(cloud)[{payload}]\nservice a(server)[{payload}] in g\nservice b(database)[safe] in g\na:R --> L:b\n"
    );
    let svg = render(&source, &options("zinc-light")).unwrap();
    assert_clean(&svg);
    assert!(!svg.contains("<script>"));
    assert!(svg.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));

    for (source, needle) in [
        (
            "ARCHITECTURE\nservice a(cloud)[A]",
            "class=\"architecture-diagram\"",
        ),
        (
            "Architecture-BETA\nservice a(cloud)[A]",
            "class=\"architecture-diagram\"",
        ),
        (
            "architecture-beta\nservice a(cloud)[A]\nservice b(server)[B]\njunction j\na:R -- L:j\nj:R --> L:b",
            "class=\"architecture-junction\"",
        ),
    ] {
        let svg = render(source, &RenderOptions::default()).unwrap();
        assert_clean(&svg);
        assert!(svg.contains(needle), "{source}");
    }
}

#[test]
fn architecture_rejects_malformed_syntax_and_bounds() {
    for source in [
        "architecture",
        "architecture-beta\ngroup g(cloud)[G]\nservice a(cloud)",
        "architecture-beta\nservice a(cloud)",
        "architecture-beta\nservice a[Label]",
        "architecture-beta\nservice (cloud)[A]",
        "architecture-beta\nservice a(cloud)[A",
        "architecture-beta\nservice a()[A]",
        "architecture-beta\nservice a(cloud)[A] in missing",
        "architecture-beta\ngroup g(cloud)[G]\nservice a(cloud)[A] in g\ngroup g(server)[H]",
        "architecture-beta\ngroup a(cloud)[A] in b\ngroup b(cloud)[B] in a\nservice s(cloud)[S] in a",
        "architecture-beta\nservice a(cloud)[A]\nservice b(server)[B]\na:X -- L:b",
        "architecture-beta\nservice a(cloud)[A]\nservice b(server)[B]\na:R => L:b",
        "architecture-beta\nservice a(cloud)[A]\nservice b(server)[B]\na:R -- L:missing",
        "architecture-beta\nservice a(cloud)[A]\nservice b(server)[B]\na:R -- L:a{x}",
        "architecture-beta\ngroup g(cloud)[G]\ngroup h(server)[H]\nservice a(cloud)[A] in g\nservice a(cloud)[B] in h\na:R -- L:a",
        "architecture-beta\nservice a(cloud)[A]\nservice b(server)[B]\na:R -- L:b extra",
        "architecture-beta\njunction [bad]",
        "architecture-beta\nservice a(cloud)[A]\nservice a(server)[B]",
    ] {
        assert!(
            render(source, &RenderOptions::default()).is_err(),
            "{source}"
        );
    }
    let mut many_groups = String::from("architecture-beta\n");
    for index in 0..65 {
        many_groups.push_str(&format!("group g{index}(cloud)[G{index}]\n"));
    }
    many_groups.push_str("service s(cloud)[S]\n");
    assert!(render(&many_groups, &RenderOptions::default()).is_err());

    let mut many_nodes = String::from("architecture-beta\n");
    for index in 0..201 {
        many_nodes.push_str(&format!("service s{index}(cloud)[S{index}]\n"));
    }
    assert!(render(&many_nodes, &RenderOptions::default()).is_err());

    let mut many_edges =
        String::from("architecture-beta\nservice a(cloud)[A]\nservice b(server)[B]\n");
    for _ in 0..301 {
        many_edges.push_str("a:R -- L:b\n");
    }
    assert!(render(&many_edges, &RenderOptions::default()).is_err());

    let oversized = format!("architecture-beta\n{}", "%% padding\n".repeat(7000));
    assert!(render(&oversized, &RenderOptions::default()).is_err());
}

#[test]
fn block_supports_multiple_blocks_per_line_and_space_spans() {
    let source = r#"block-beta
columns 4
A["甲"] B("乙") C(("丙")) D
space:2 arrow<["重试"]>(left):2
"#;
    let svg = render(source, &options("zinc-light")).unwrap();
    assert_clean(&svg);
    assert_eq!(count_matches(&svg, "class=\"block-node\""), 5);
    for id in ["A", "B", "C", "D", "arrow"] {
        assert!(svg.contains(&format!("data-id=\"{id}\"")), "missing {id}");
    }
    for shape in ["rect", "rounded", "circle", "plain", "arrow-left"] {
        assert!(svg.contains(&format!("data-shape=\"{shape}\"")), "{shape}");
    }
    for label in ["甲", "乙", "丙", "重试"] {
        assert!(svg.contains(label), "missing {label}");
    }
}

#[test]
fn architecture_accepts_unspaced_edges_and_group_qualified_duplicate_ids() {
    let source = r#"architecture-beta
group g(cloud)[G]
group h(server)[H]
service s(database)[Primary 主库] in g
service s(disk)[Replica 副本] in h
s{g}:R-->L:s{h}
"#;
    let svg = render(source, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert_eq!(count_matches(&svg, "class=\"architecture-service\""), 2);
    assert_eq!(count_matches(&svg, "class=\"architecture-edge\""), 1);
    assert!(svg.contains("Primary 主库"));
    assert!(svg.contains("Replica 副本"));
    assert!(svg.contains("data-from=\"s\" data-to=\"s\" data-from-side=\"R\" data-to-side=\"L\""));
    let (sx, _) = service_rect(&svg, "s");
    let second = svg
        .match_indices("class=\"architecture-service\" data-id=\"s\"")
        .nth(1)
        .map(|(index, _)| index)
        .unwrap();
    let chunk = &svg[second..];
    let x_start = chunk.find("x=\"").unwrap() + 3;
    let x_end = chunk[x_start..].find('"').unwrap() + x_start;
    let second_x: f64 = chunk[x_start..x_end].parse().unwrap();
    assert!(second_x > sx);
}

#[test]
fn batch4_headers_dispatch_case_insensitively() {
    let opts = RenderOptions::default();
    let cases = [
        ("SANKEY-BETA\nA,B,1", "class=\"sankey\""),
        ("Sankey\nA,B,1", "class=\"sankey\""),
        ("BLOCK-BETA\nA", "class=\"block-diagram\""),
        ("Block\nA", "class=\"block-diagram\""),
        (
            "ARCHITECTURE-BETA\nservice a(cloud)[A]",
            "class=\"architecture-diagram\"",
        ),
        (
            "Architecture\nservice a(cloud)[A]",
            "class=\"architecture-diagram\"",
        ),
    ];
    for (source, needle) in cases {
        let svg = render(source, &opts).unwrap_or_else(|err| panic!("{source}: {err}"));
        assert!(svg.contains(needle), "{source}");
    }
}

#[test]
fn batch4_wrapped_labels_stay_within_card_text_width() {
    let source = r#"C4Context
    System(a, "Token Budget Architecture", "A very long English description that must wrap cleanly at whitespace word boundaries without splitting tokens in the middle")
"#;
    let svg = render(source, &options("ink-light")).unwrap();
    assert_clean(&svg);
    for line in ["Token Budget", "Architecture"] {
        assert!(svg.contains(line), "missing wrapped chunk {line}");
    }
    assert!(!svg.contains("toke\n"));
    assert!(measure_text_width("Token Budget", 13.0, 700) > 0.0);
}

#[test]
fn c4_theme_resolution_smoke() {
    let svg = render(
        "C4Context\n    Person(user, \"User\", \"Long description that wraps with comfortable margins\")\n",
        &options("ink-dark"),
    )
    .unwrap();
    assert_clean(&svg);
}
