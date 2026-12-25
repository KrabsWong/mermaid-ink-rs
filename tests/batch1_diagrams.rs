use mermaid_ink_rs::{RenderOptions, render, theme};

const PIE_RICH: &str = r#"pie showData title 浏览器份额 Browser Share
"Chrome 浏览器" : 60
"Safari 浏览器" : 20
"Firefox" : 10
"Edge" : 6
"Other 其他" : 4
"#;

const QUADRANT_RICH: &str = r#"quadrantChart
title 目标象限 Campaign Quadrant
x-axis Low Reach --> High Reach 触达
y-axis Low Engagement --> High Engagement 互动
quadrant-1 Expand 扩张
quadrant-2 Promote 推广
quadrant-3 Monitor 观测
quadrant-4 Improve 改进
Campaign A: [0.25, 0.65]
Campaign B 中文: [0.78, 0.84] radius: 8 color: #f97316
Campaign C: [0.72, 0.22] :::active
Campaign D: [0.18, 0.15]
"#;

const PACKET_RICH: &str = r#"packet-beta
title IPv4 数据包头 IPv4 Header
0-3: "Version"
4-7: "IHL"
8-15: "服务类型 Type of Service"
16-31: "Total Length"
+16: "Identification"
+3: "Flags"
+13: "Fragment Offset"
+8: "TTL"
+8: "Protocol"
+16: "Header Checksum"
+20: "Options 选项"
+32: "Source Address"
+32: "Destination Address"
"#;

const TIMELINE_RICH: &str = r#"timeline
title 产品发布历程 Product Timeline
section 早期规划
2021 : 项目启动 : 需求调研
: 完成原型设计
2022 : 内测上线
section 快速增长
2023 : 正式发布 : 用户破百万
: 国际化版本
: 性能优化 : 社区建设
2024 : 生态开放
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

fn svg_width(svg: &str) -> f64 {
    let start = svg.find("width=\"").unwrap() + "width=\"".len();
    let end = svg[start..].find('"').unwrap() + start;
    svg[start..end].parse().unwrap()
}

fn count_matches(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

#[test]
fn pie_renders_rich_show_data_with_cjk_and_percentages() {
    let svg = render(PIE_RICH, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"pie\""));
    assert!(svg.contains("浏览器份额 Browser Share"));
    assert!(svg.contains("Chrome 浏览器 (60)"));
    assert!(svg.contains("Safari 浏览器 (20)"));
    assert!(svg.contains("Other 其他 (4)"));
    assert!(svg.contains("60%"));
    assert!(svg.contains("20%"));
    assert!(svg.contains("6%"));
    assert!(!svg.contains(">4%<"));
    assert_eq!(count_matches(&svg, "class=\"pie-slice\""), 5);
}

#[test]
fn pie_handles_single_slice_and_separate_title() {
    let svg = render("pie\n\"全部\" : 100", &options("zinc-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("<circle"));
    assert!(!svg.contains("<path"));
    assert!(svg.contains("全部"));
    assert!(svg.contains("100%"));

    let titled = render(
        "pie\n\"甲\" : 1\n\"乙\" : 3\ntitle Separate Title",
        &options("ink-dark"),
    )
    .unwrap();
    assert_clean(&titled);
    assert!(titled.contains("Separate Title"));
    assert!(titled.contains("甲"));
    assert!(titled.contains("乙"));
}

#[test]
fn pie_rejects_malformed_input() {
    for source in [
        "pie",
        "pie sweep",
        "pie title",
        "pie\n\"A\" : 0",
        "pie\n\"A\" : -5",
        "pie\n\"A\" : NaN",
        "pie\n\"A\" : inf",
        "pie\nA : 10",
        "pie\n\"A\" 10",
        "pie\n\"\" : 10",
        "pie\n\"A\" : 10\nnot a slice",
    ] {
        assert!(
            render(source, &RenderOptions::default()).is_err(),
            "{source}"
        );
    }
}

#[test]
fn quadrant_renders_rich_points_titles_and_axes() {
    let svg = render(QUADRANT_RICH, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"quadrant-chart\""));
    assert!(svg.contains("Expand 扩张"));
    assert!(svg.contains("Promote 推广"));
    assert!(svg.contains("Monitor 观测"));
    assert!(svg.contains("Improve 改进"));
    assert!(svg.contains("Low Reach"));
    assert!(svg.contains("High Engagement 互动"));
    assert!(svg.contains("Campaign B 中文"));
    assert_eq!(count_matches(&svg, "class=\"quadrant-point\""), 4);
    assert_eq!(count_matches(&svg, "class=\"quadrant-fill\""), 4);
    assert!(svg.contains("data-quadrant=\"1\""));
    assert!(svg.contains("data-quadrant=\"4\""));
}

#[test]
fn quadrant_accepts_single_axis_labels_and_multiline_titles() {
    let source = r#"quadrantChart
title 时间与价值
x-axis 时间
y-axis 价值
A: [0.2, 0.3]
B: [0.8, 0.7]
"#;
    let svg = render(source, &options("zinc-dark")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("时间与价值"));
    assert!(svg.contains("时间"));
    assert!(svg.contains("价值"));
    assert!(svg.contains("A"));
    assert!(svg.contains("B"));
}

#[test]
fn quadrant_rejects_malformed_input() {
    for source in [
        "quadrantChart",
        "quadrantChart\nA: [1.2, 0.5]",
        "quadrantChart\nA: [-0.1, 0.5]",
        "quadrantChart\nA: [0.5, NaN]",
        "quadrantChart\nA: [0.5]",
        "quadrantChart\nA: [0.5, 0.5, 0.2]",
        "quadrantChart\nA: 0.5, 0.5",
        "quadrantChart\nA [0.5, 0.5]",
        "quadrantChart\nx-axis A --> B\nx-axis C --> D\nA: [0.5, 0.5]",
        "quadrantChart\ny-axis Low --> High\ny-axis Again --> High\nA: [0.5, 0.5]",
        "quadrantChart\nquadrant-1\nA: [0.5, 0.5]",
        "quadrantChart\nA: [0.5, 0.5]\nunknown line",
    ] {
        assert!(
            render(source, &RenderOptions::default()).is_err(),
            "{source}"
        );
    }
}

#[test]
fn packet_renders_relative_bits_and_cross_row_splits() {
    let svg = render(PACKET_RICH, &options("ink-dark")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"packet-diagram\""));
    assert!(svg.contains("IPv4 数据包头 IPv4 Header"));
    assert!(svg.contains(">31</text>"));
    assert_eq!(count_matches(&svg, "data-label=\"Source Address\""), 2);
    assert_eq!(count_matches(&svg, "data-label=\"Destination Address\""), 2);
    assert!(svg.contains("data-start=\"116\""));
    assert!(svg.contains("data-end=\"127\""));
    assert!(svg.contains("data-start=\"128\""));
    assert!(svg.contains("data-end=\"147\""));
    assert!(svg.contains("服务类型 Type of Service"));
}

#[test]
fn packet_fits_narrow_one_bit_cjk_labels() {
    let source = r#"packet
title 标志位 Flags
0-7: "版本 Version"
8: "标志位"
9: "B"
+2: "保留 Rsv"
"#;
    let svg = render(source, &options("zinc-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("标志位"));
    assert!(svg.contains("<tspan"), "narrow CJK label should wrap");
    assert_eq!(count_matches(&svg, "class=\"packet-field\""), 4);
}

#[test]
fn packet_rejects_malformed_input() {
    for source in [
        "packet-beta\ntitle Only Title",
        "packet-beta\n0-7: \"A\"\n4-9: \"B\"",
        "packet-beta\n0-7: \"A\"\n3-4: \"B\"",
        "packet\n8-4: \"A\"",
        "packet\n0-2048: \"A\"",
        "packet\n0-7: \"A\"\n+0: \"B\"",
        "packet\n0-7: A",
        "packet\nfoo: \"A\"",
        "packet\n0-7 \"A\"",
        "packet-beta\n-1: \"A\"",
    ] {
        assert!(
            render(source, &RenderOptions::default()).is_err(),
            "{source}"
        );
    }
}

#[test]
fn timeline_renders_sections_continuations_and_cards() {
    let svg = render(TIMELINE_RICH, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"timeline\""));
    assert!(svg.contains("产品发布历程 Product Timeline"));
    assert!(svg.contains("早期规划"));
    assert!(svg.contains("快速增长"));
    assert!(svg.contains("项目启动"));
    assert!(svg.contains("完成原型设计"));
    assert!(svg.contains("国际化版本"));
    assert!(svg.contains("生态开放"));
    assert_eq!(count_matches(&svg, "class=\"timeline-section\""), 2);
    assert_eq!(count_matches(&svg, "class=\"timeline-period\""), 4);
    assert_eq!(count_matches(&svg, "class=\"timeline-event\""), 10);
    assert!(svg.contains("class=\"timeline-spine\""));
}

#[test]
fn timeline_wraps_long_cjk_and_english_text() {
    let source = r#"timeline
title 这是一个非常非常长的中文标题用于验证时间线标题自动换行不会溢出
section 一个非常非常长的章节名称用于验证色带标题换行
2024 : 这是一个特别长的中文事件描述，用于确认事件卡片会按中文宽度自动换行并且不会溢出卡片边界。
: Another very long English event description that must wrap cleanly within the event card boundaries without any overflow.
"#;
    let svg = render(source, &options("zinc-dark")).unwrap();
    assert_clean(&svg);
    assert!(svg.matches("<tspan").count() >= 4);
    assert!(svg.contains("这是"));
    assert!(svg.contains("Another"));
}

#[test]
fn timeline_supports_single_period_without_section() {
    let svg = render("timeline\n2024 : Single Event", &options("zinc-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"timeline-spine\""));
    assert_eq!(count_matches(&svg, "class=\"timeline-section\""), 0);
    assert_eq!(count_matches(&svg, "class=\"timeline-period\""), 1);
    assert_eq!(count_matches(&svg, "class=\"timeline-event\""), 1);
}

#[test]
fn timeline_rejects_malformed_input() {
    for source in [
        "timeline\n: orphan continuation",
        "timeline\nsection Only Section",
        "timeline\n2024 :",
        "timeline\n2024",
        "timeline\nsection\n2024 : Event",
        "timeline\n2024 : Event\n: ",
        "timeline\ntitle\n2024 : Event",
    ] {
        assert!(
            render(source, &RenderOptions::default()).is_err(),
            "{source}"
        );
    }
}

#[test]
fn all_batch1_diagrams_render_in_builtin_themes() {
    let diagrams = [
        ("pie", PIE_RICH),
        ("quadrant", QUADRANT_RICH),
        ("packet", PACKET_RICH),
        ("timeline", TIMELINE_RICH),
    ];
    for theme_name in ["ink-light", "ink-dark", "zinc-light", "zinc-dark"] {
        let render_options = options(theme_name);
        for (name, source) in diagrams {
            let svg = render(source, &render_options)
                .unwrap_or_else(|err| panic!("{name} failed in {theme_name}: {err}"));
            assert_clean(&svg);
            assert!(
                svg.contains("width=\"100%\" height=\"100%\""),
                "{name} missing background in {theme_name}"
            );
            assert!(svg_width(&svg) > 0.0);
        }
    }
    let pie_light = render(PIE_RICH, &options("ink-light")).unwrap();
    let pie_dark = render(PIE_RICH, &options("ink-dark")).unwrap();
    let zinc_light = render(PIE_RICH, &options("zinc-light")).unwrap();
    let zinc_dark = render(PIE_RICH, &options("zinc-dark")).unwrap();
    assert_ne!(pie_light, pie_dark);
    assert_ne!(zinc_light, zinc_dark);
}

#[test]
fn transparent_padding_and_font_options_are_respected() {
    let diagrams = [
        ("pie", PIE_RICH),
        ("quadrant", QUADRANT_RICH),
        ("packet", PACKET_RICH),
        ("timeline", TIMELINE_RICH),
    ];
    for (name, source) in diagrams {
        let mut transparent = options("zinc-dark");
        transparent.transparent = true;
        transparent.font = "Custom Font".into();
        transparent.padding = 12.0;
        let svg = render(source, &transparent).unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_clean(&svg);
        assert!(!svg.contains("width=\"100%\" height=\"100%\""), "{name}");
        assert!(svg.contains("font-family=\"Custom Font, system-ui, sans-serif\""));

        let normal = render(source, &options("zinc-light")).unwrap();
        let mut padded = options("zinc-light");
        padded.padding = 64.0;
        let wide = render(source, &padded).unwrap();
        assert!(
            svg_width(&wide) > svg_width(&normal),
            "{name} padding should increase width"
        );
    }
}

#[test]
fn all_batch1_diagrams_xml_escape_user_strings() {
    let payload = "<script>alert(1)</script>";
    let pie_source = format!("pie title {payload}\n\"{payload}\" : 10\n\"Safe\" : 5");
    let quadrant_source =
        format!("quadrantChart\ntitle {payload}\n{payload}: [0.5, 0.5]\nSafe: [0.2, 0.8]");
    let packet_source = format!("packet-beta\ntitle {payload}\n0-7: \"{payload}\"");
    let timeline_source =
        format!("timeline\ntitle {payload}\nsection {payload}\n{payload} : {payload}");
    for (name, source) in [
        ("pie", pie_source),
        ("quadrant", quadrant_source),
        ("packet", packet_source),
        ("timeline", timeline_source),
    ] {
        let svg =
            render(&source, &options("zinc-light")).unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_clean(&svg);
        assert!(!svg.contains("<script>"), "{name} leaked raw tag");
        assert!(
            svg.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
            "{name} missing escaped payload"
        );
    }
}

#[test]
fn batch1_headers_dispatch_case_insensitively() {
    let render_options = RenderOptions::default();
    let cases = [
        ("PIE\n\"A\" : 1", "class=\"pie-slice\""),
        ("QuadrantChart\nA: [0.5, 0.5]", "class=\"quadrant-point\""),
        ("PACKET\n0-7: \"A\"", "class=\"packet-field\""),
        ("TIMELINE\n2024 : Event", "class=\"timeline-spine\""),
        (
            "xyChart-BETA horizontal\nx-axis [A,B]\nbar [1,2]",
            "class=\"xychart-bar",
        ),
        (
            "XYCHART HORIZONTAL\nx-axis [A,B]\nbar [1,2]",
            "class=\"xychart-bar",
        ),
    ];
    for (source, needle) in cases {
        let svg = render(source, &render_options).unwrap_or_else(|err| panic!("{source}: {err}"));
        assert!(svg.contains(needle), "{source}");
    }
}

#[test]
fn batch1_rejects_oversize_input_and_bounds_counts() {
    let mut oversized = String::from("pie\n");
    while oversized.len() <= 70_000 {
        oversized.push_str("\"slice\" : 1\n");
    }
    assert!(render(&oversized, &RenderOptions::default()).is_err());

    let mut many_slices = String::from("pie\n");
    for index in 0..250 {
        many_slices.push_str(&format!("\"S{index}\" : 1\n"));
    }
    assert!(render(&many_slices, &RenderOptions::default()).is_err());

    let mut many_points = String::from("quadrantChart\n");
    for index in 0..250 {
        many_points.push_str(&format!("P{index}: [0.5, 0.5]\n"));
    }
    assert!(render(&many_points, &RenderOptions::default()).is_err());

    let mut many_fields = String::from("packet\n");
    for index in 0..300 {
        many_fields.push_str(&format!("{index}: \"F{index}\"\n"));
    }
    assert!(render(&many_fields, &RenderOptions::default()).is_err());
}
