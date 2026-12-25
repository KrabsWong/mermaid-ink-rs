use mermaid_ink_rs::{RenderOptions, gantt, gitgraph, mindmap, render, theme};

const GANTT_RICH: &str = r#"gantt
    title 项目路线图 Roadmap Plan
    dateFormat YYYY-MM-DD
    axisFormat %m-%d
    excludes weekends
    todayMarker off
    section 规划与设计
    需求调研 :done, des1, 2026-01-05, 5d
    原型设计 :active, des2, after des1, 3d
    评审通过 :crit, milestone, m1, after des2, 0d
    section 开发与交付
    核心引擎 :dev1, after m1, 10d
    界面集成 :dev2, after des1 des2, 1w
    风险缓冲 :crit, dev3, after dev2, 2d
    文档与测试 :doc1, 24h
"#;

const GITGRAPH_RICH: &str = r#"gitGraph LR:
    commit id: "init" tag: "v0.1"
    branch 开发 order: 2
    commit id: "feat-a" type: HIGHLIGHT
    commit id: "feat-b" tag: "beta" type: REVERSE
    checkout main
    commit id: "base" type: NORMAL
    merge 开发 id: "merge-1" tag: "v1.0" type: HIGHLIGHT
    branch hotfix order: 1
    commit id: "fix-1"
    switch main
    cherry-pick id: "fix-1" parent: "init" tag: "picked"
    checkout hotfix
    commit id: "fix-2"
"#;

const MINDMAP_RICH: &str = r#"mindmap
  root((产品规划 Central Idea))
    [市场调研 Market]
      (用户访谈<br/>User Interviews)
      竞品分析 :::highlight
      ::icon(fa fa-book)
    arch{{技术架构 Tech}}
      ))核心引擎((
      cloud)云端部署(
        ((节点一))
          [深层节点<br/>Deep Node]
            (更深一层)
    money[商业化 Revenue]
      ::icon(fa fa-chart-line)
      收入增长
    )云形态(
    ))爆发形态((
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
fn gantt_renders_sections_statuses_after_chains_milestones_and_weekends() {
    let svg = render(GANTT_RICH, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"gantt\""));
    assert!(svg.contains("项目路线图 Roadmap Plan"));
    assert!(svg.contains("规划与设计"));
    assert!(svg.contains("开发与交付"));
    assert!(svg.contains("需求调研"));
    assert!(svg.contains("原型设计"));
    assert!(svg.contains("评审通过"));
    assert!(svg.contains("核心引擎"));
    assert!(svg.contains("界面集成"));
    assert!(svg.contains("风险缓冲"));
    assert!(svg.contains("文档与测试"));
    assert_eq!(count_matches(&svg, "class=\"gantt-bar\""), 6);
    assert_eq!(
        count_matches(&svg, "class=\"gantt-bar\" data-status=\"done\""),
        1
    );
    assert_eq!(
        count_matches(&svg, "class=\"gantt-bar\" data-status=\"active\""),
        1
    );
    assert_eq!(
        count_matches(&svg, "class=\"gantt-bar\" data-status=\"crit\""),
        1
    );
    assert_eq!(
        count_matches(&svg, "class=\"gantt-bar\" data-status=\"normal\""),
        3
    );
    assert_eq!(count_matches(&svg, "<polygon class=\"gantt-milestone\""), 1);
    assert!(count_matches(&svg, "class=\"gantt-weekend\"") > 0);
    assert!(svg.contains("data-id=\"des1\""));
    assert!(svg.contains("data-id=\"m1\""));
    assert!(svg.contains("data-id=\"doc1\""));
    assert!(!svg.contains("gantt-today"));
}

#[test]
fn gantt_supports_all_date_and_axis_formats_and_durations() {
    let cases = [
        (
            "YYYY-MM-DD",
            "%Y-%m-%d",
            "2026-01-05",
            "2026-01-09",
            "2026-01-05",
        ),
        ("YYYY/MM/DD", "%m-%d", "2026/01/05", "2026/01/09", "01-05"),
        ("DD-MM-YYYY", "%m/%d", "05-01-2026", "09-01-2026", "01/05"),
        ("MM-DD-YYYY", "%b %d", "01-05-2026", "01-09-2026", "Jan 05"),
    ];
    for (date_format, axis_format, start, end, expected_tick) in cases {
        let source = format!(
            "gantt\n    dateFormat {date_format}\n    axisFormat {axis_format}\n    todayMarker off\n    Task :t1, {start}, {end}\n"
        );
        let svg = render(&source, &options("zinc-light")).unwrap();
        assert_clean(&svg);
        assert!(
            svg.contains(expected_tick),
            "missing {expected_tick} for {date_format}/{axis_format}"
        );
    }

    let durations = r#"gantt
    dateFormat YYYY/MM/DD
    axisFormat %Y-%m-%d
    todayMarker off
    A :a1, 2026/01/01, 1M
    B :milestone, m1, 2026/02/01, 0d
    C :c1, 2w
    D :d1, 24h
    E :e1, 0d
"#;
    let svg = render(durations, &options("zinc-dark")).unwrap();
    assert_clean(&svg);
    assert_eq!(count_matches(&svg, "class=\"gantt-bar\""), 4);
    assert_eq!(count_matches(&svg, "<polygon class=\"gantt-milestone\""), 1);
    assert!(svg.contains("Feb 01") || svg.contains("2026-02"));
}

#[test]
fn gantt_weekend_exclusion_shades_and_explicit_dates_work() {
    let without = r#"gantt
    dateFormat DD-MM-YYYY
    axisFormat %m/%d
    todayMarker off
    A :a1, 05-01-2026, 5d
"#;
    let svg_without = render(without, &options("zinc-light")).unwrap();
    assert_clean(&svg_without);
    assert!(!svg_without.contains("class=\"gantt-weekend\""));

    let with = r#"gantt
    dateFormat DD-MM-YYYY
    axisFormat %m/%d
    excludes weekends
    todayMarker off
    A :a1, 05-01-2026, 5d
    B :b1, after a1, 1d
"#;
    let svg_with = render(with, &options("zinc-light")).unwrap();
    assert_clean(&svg_with);
    assert!(count_matches(&svg_with, "class=\"gantt-weekend\"") > 0);
    assert!(svg_with.contains("data-id=\"a1\""));
    assert!(svg_with.contains("data-id=\"b1\""));
}

#[test]
fn gitgraph_renders_branches_merges_cherry_pick_tags_and_types() {
    let svg = render(GITGRAPH_RICH, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"gitgraph\""));
    assert!(svg.contains("data-orientation=\"LR\""));
    assert_eq!(count_matches(&svg, "class=\"gitgraph-branch\""), 3);
    assert_eq!(count_matches(&svg, "class=\"gitgraph-lane\""), 3);
    assert_eq!(count_matches(&svg, "class=\"gitgraph-commit\""), 8);
    assert!(svg.contains("data-branch=\"main\""));
    assert!(svg.contains("开发"));
    assert!(svg.contains("hotfix"));
    for id in [
        "init", "feat-a", "feat-b", "base", "merge-1", "fix-1", "fix-2",
    ] {
        assert!(svg.contains(&format!("data-id=\"{id}\"")), "{id}");
    }
    for tag in ["v0.1", "beta", "v1.0", "picked"] {
        assert!(svg.contains(&format!("data-tag=\"{tag}\"")), "{tag}");
    }
    assert_eq!(count_matches(&svg, "class=\"gitgraph-tag\""), 4);
    assert!(svg.contains("marker-normal"));
    assert!(svg.contains("marker-highlight"));
    assert!(svg.contains("marker-reverse"));
    assert!(svg.contains("marker-merge"));
    assert!(svg.contains("data-kind=\"branch\""));
    assert!(svg.contains("data-kind=\"merge\""));
    assert!(svg.contains("data-kind=\"cherry-pick\""));
    assert!(svg.contains("data-kind=\"normal\""));
    assert!(svg.contains("stroke-dasharray=\"5 4\""));
    assert_eq!(count_matches(&svg, "stroke-dasharray=\"5 4\""), 1);
}

#[test]
fn gitgraph_supports_tb_bt_and_legacy_headers() {
    let tb_source = r#"gitGraph TB:
    commit id: "one"
    branch side
    commit id: "two" tag: "t"
    checkout main
    merge side id: "m"
"#;
    let tb = render(tb_source, &options("zinc-dark")).unwrap();
    assert_clean(&tb);
    assert!(tb.contains("data-orientation=\"TB\""));
    assert!(tb.contains("data-id=\"one\""));
    assert!(tb.contains("data-id=\"two\""));
    assert!(tb.contains("data-id=\"m\""));
    assert!(tb.contains("data-tag=\"t\""));
    assert!(tb.contains("marker-merge"));

    let bt_source = r#"gitGraph BT:
    commit id: "root"
    branch side
    commit id: "side-1"
    checkout main
    commit id: "main-2"
    cherry-pick id: "side-1"
"#;
    let bt = render(bt_source, &options("ink-dark")).unwrap();
    assert_clean(&bt);
    assert!(bt.contains("data-orientation=\"BT\""));
    assert!(bt.contains("data-kind=\"cherry-pick\""));
    assert!(bt.contains("data-kind=\"branch\""));

    let legacy = render("gitGraph:\n    commit id: \"a\"", &options("ink-light")).unwrap();
    assert_clean(&legacy);
    assert!(legacy.contains("data-orientation=\"LR\""));
    assert!(legacy.contains("data-id=\"a\""));
}

#[test]
fn gitgraph_cherry_pick_parent_selects_the_base_commit() {
    let source = r#"gitGraph LR:
    commit id: "a"
    commit id: "c"
    branch side
    commit id: "b"
    checkout main
    cherry-pick id: "b" parent: "a" tag: "picked"
"#;
    let svg = render(source, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(
        svg.contains("class=\"gitgraph-edge\" data-kind=\"normal\" data-from=\"a\" data-to=\"c0\""),
        "{svg}"
    );
    assert!(svg.contains(
        "class=\"gitgraph-edge\" data-kind=\"cherry-pick\" data-from=\"b\" data-to=\"c0\""
    ));
    assert!(svg.contains("data-tag=\"picked\""));
    assert!(svg.contains("stroke-dasharray=\"5 4\""));
}

#[test]
fn mindmap_renders_all_shapes_metadata_multiline_cjk_and_deep_nesting() {
    let svg = render(MINDMAP_RICH, &options("ink-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("class=\"mindmap\""));
    assert!(svg.contains("产品规划 Central Idea"));
    assert!(svg.contains("市场调研 Market"));
    assert!(svg.contains("用户访谈"));
    assert!(svg.contains("User Interviews"));
    assert!(svg.contains("竞品分析"));
    assert!(svg.contains("技术架构 Tech"));
    assert!(svg.contains("核心引擎"));
    assert!(svg.contains("云端部署"));
    assert!(svg.contains("节点一"));
    assert!(svg.contains("深层节点"));
    assert!(svg.contains("Deep Node"));
    assert!(svg.contains("更深一层"));
    assert!(svg.contains("商业化 Revenue"));
    assert!(svg.contains("收入增长"));
    assert!(svg.contains("云形态"));
    assert!(svg.contains("爆发形态"));
    assert!(svg.contains("data-id=\"arch\""));
    assert!(svg.contains("data-id=\"cloud\""));

    assert_eq!(count_matches(&svg, "class=\"mindmap-node\""), 14);
    assert_eq!(count_matches(&svg, "class=\"mindmap-edge\""), 13);
    assert_eq!(count_matches(&svg, "data-shape=\"circle\" data-depth="), 2);
    assert_eq!(count_matches(&svg, "data-shape=\"rounded\" data-depth="), 2);
    assert_eq!(count_matches(&svg, "data-shape=\"rect\" data-depth="), 3);
    assert_eq!(count_matches(&svg, "data-shape=\"hexagon\" data-depth="), 1);
    assert_eq!(count_matches(&svg, "data-shape=\"bang\" data-depth="), 2);
    assert_eq!(count_matches(&svg, "data-shape=\"cloud\" data-depth="), 2);
    assert_eq!(count_matches(&svg, "data-shape=\"pill\" data-depth="), 2);
    assert!(count_matches(&svg, "<tspan") >= 4);
    assert!(!svg.contains("::icon"));
    assert!(!svg.contains("fa-book"));
    assert!(!svg.contains("fa-chart-line"));
    assert!(!svg.contains("highlight"));
    assert!(!svg.contains(":::"));
}

#[test]
fn mindmap_splits_branches_both_sides_and_handles_single_branch() {
    let both = r#"mindmap
  root((Root))
    Right
    Left
"#;
    let svg = render(both, &options("zinc-light")).unwrap();
    assert_clean(&svg);
    assert!(svg.contains("data-label=\"Right\""));
    assert!(svg.contains("data-label=\"Left\""));
    let root_line = svg
        .lines()
        .find(|line| line.contains("class=\"mindmap-node\"") && line.contains("data-depth=\"0\""))
        .unwrap();
    let root_cx = root_line
        .split("<ellipse cx=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .parse::<f64>()
        .unwrap();
    let child_positions: Vec<(f64, f64)> = svg
        .match_indices("<g class=\"mindmap-node\"")
        .skip(1)
        .map(|(start, _)| {
            let chunk = &svg[start..];
            let x = if let Some(rest) = chunk.split("<rect x=\"").nth(1) {
                rest.split('"').next().unwrap().parse::<f64>().unwrap()
            } else {
                chunk
                    .split("<ellipse cx=\"")
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
                    .parse::<f64>()
                    .unwrap()
            };
            let y = if let Some(rest) = chunk.split("<rect x=\"").nth(1) {
                rest.split("y=\"")
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
                    .parse::<f64>()
                    .unwrap()
            } else {
                chunk
                    .split("<ellipse cx=\"")
                    .nth(1)
                    .unwrap()
                    .split("cy=\"")
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
                    .parse::<f64>()
                    .unwrap()
            };
            (x, y)
        })
        .collect();
    assert_eq!(child_positions.len(), 2);
    assert!(
        child_positions
            .iter()
            .any(|(rect_x, _)| *rect_x + 40.0 < root_cx)
            || child_positions.iter().any(|(x, _)| *x < root_cx),
        "expected a left-side branch"
    );
    assert!(
        child_positions.iter().any(|(x, _)| *x > root_cx),
        "expected a right-side branch"
    );

    let single = render("mindmap\n  root\n    Only Child", &options("zinc-dark")).unwrap();
    assert_clean(&single);
    assert!(single.contains("Only Child"));
    assert_eq!(count_matches(&single, "class=\"mindmap-edge\""), 1);
}

#[test]
fn all_batch2_diagrams_render_in_builtin_themes() {
    let diagrams = [
        ("gantt", GANTT_RICH),
        ("gitgraph", GITGRAPH_RICH),
        ("mindmap", MINDMAP_RICH),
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
    for (name, source) in diagrams {
        let ink_light = render(source, &options("ink-light")).unwrap();
        let ink_dark = render(source, &options("ink-dark")).unwrap();
        let zinc_light = render(source, &options("zinc-light")).unwrap();
        let zinc_dark = render(source, &options("zinc-dark")).unwrap();
        assert_ne!(ink_light, ink_dark, "{name}");
        assert_ne!(zinc_light, zinc_dark, "{name}");
    }
}

#[test]
fn transparent_padding_and_font_options_are_respected() {
    let diagrams = [
        ("gantt", GANTT_RICH),
        ("gitgraph", GITGRAPH_RICH),
        ("mindmap", MINDMAP_RICH),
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
fn all_batch2_diagrams_xml_escape_user_strings() {
    let payload = "<script>alert(1)</script>";
    let gantt_source =
        format!("gantt\ntitle {payload}\nsection {payload}\n{payload} :done, t1, 2026-01-05, 5d\n");
    let gitgraph_source = format!(
        "gitGraph LR:\nbranch \"{payload}\"\ncommit id: \"{payload}\" tag: \"{payload}\"\ncheckout main\ncommit id: \"safe\"\n"
    );
    let mindmap_source = format!("mindmap\n  root(({payload}))\n    [{payload}]\n    {payload}\n");
    for (name, source) in [
        ("gantt", gantt_source),
        ("gitgraph", gitgraph_source),
        ("mindmap", mindmap_source),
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
fn batch2_headers_dispatch_case_insensitively() {
    let render_options = RenderOptions::default();
    let cases = [
        (
            "GANTT\ndateFormat YYYY-MM-DD\nTask :t1, 2026-01-05, 2d",
            "class=\"gantt\"",
        ),
        ("GitGraph LR:\ncommit id: \"a\"", "class=\"gitgraph\""),
        ("GITGRAPH:\ncommit id: \"a\"", "class=\"gitgraph\""),
        ("GITGRAPH TB\ncommit id: \"a\"", "data-orientation=\"TB\""),
        ("MINDMAP\nroot((Root))", "class=\"mindmap\""),
        ("MindMap\n  root\n    child", "class=\"mindmap\""),
    ];
    for (source, needle) in cases {
        let svg = render(source, &render_options).unwrap_or_else(|err| panic!("{source}: {err}"));
        assert!(svg.contains(needle), "{source}");
    }
}

#[test]
fn gantt_rejects_malformed_syntax() {
    assert!(gantt::render("notgantt", &RenderOptions::default()).is_err());
    for source in [
        "gantt",
        "gantt extra\nTask :t1, 2026-01-05, 2d",
        "gantt\nTask without colon",
        "gantt\nTask :",
        "gantt\nTask :done",
        "gantt\nTask :t1, 2026-02-30, 5d",
        "gantt\nTask :t1, 2026-01-05",
        "gantt\nTask :t1, 2026-01-10, 2026-01-05",
        "gantt\nTask :after missing, 5d",
        "gantt\nTask :after, 5d",
        "gantt\nTask :t1, 2026-01-05, -2d",
        "gantt\nTask :t1, 2026-01-05, 5x",
        "gantt\nTask :\"\", 2026-01-05, 2d",
        "gantt\nTask :t1, 2026-01-05, 5d, 2026-01-10",
        "gantt\ndateFormat YYYY/MM",
        "gantt\ndateFormat YYYY/MM/DD\nTask :t1, 2026-01-05, 2d",
        "gantt\naxisFormat %H:%M",
        "gantt\nexcludes weekdays",
        "gantt\ntodayMarker sometimes",
        "gantt\ntitle",
        "gantt\nsection",
    ] {
        assert!(
            render(source, &RenderOptions::default()).is_err(),
            "{source}"
        );
    }
}

#[test]
fn gitgraph_rejects_malformed_syntax() {
    assert!(gitgraph::render("notgitgraph", &RenderOptions::default()).is_err());
    for source in [
        "gitGraph RL:\ncommit",
        "gitGraph\nunknown",
        "gitGraph\ncommit id: \"a\"\ncommit id: \"a\"",
        "gitGraph\ncommit id: \"unterminated",
        "gitGraph\ncommit foo: \"bar\"",
        "gitGraph\ncommit type: BOGUS",
        "gitGraph\ncommit id: \"\"",
        "gitGraph\ncommit id \"a\"",
        "gitGraph\nbranch",
        "gitGraph\ncommit\nbranch main",
        "gitGraph\nbranch feat order: nope",
        "gitGraph\ncheckout missing",
        "gitGraph\nswitch missing",
        "gitGraph\ncommit\nmerge missing",
        "gitGraph\ncommit\nmerge main",
        "gitGraph\nbranch side\ncheckout main\ncommit\nmerge side",
        "gitGraph\ncommit\ncherry-pick id: \"missing\"",
        "gitGraph\ncommit id: \"a\"\ncherry-pick id: \"a\" parent: \"nope\"",
        "gitGraph\ncommit id: \"a\"\ncherry-pick id: \"a\" parent: \"a\"",
        "gitGraph\ncommit id: \"a\"\ncherry-pick",
        "gitGraph\nbranch \"\"",
    ] {
        assert!(
            render(source, &RenderOptions::default()).is_err(),
            "{source}"
        );
    }
}

#[test]
fn mindmap_rejects_malformed_syntax() {
    assert!(mindmap::render("flowchart\nA", &RenderOptions::default()).is_err());
    let mut too_deep = String::from("mindmap\nroot\n");
    for depth in 1..=26 {
        too_deep.push_str(&"  ".repeat(depth));
        too_deep.push_str("N\n");
    }
    for source in [
        "mindmap",
        "mindmap extra\nroot",
        "mindmap\nroot((unclosed)",
        "mindmap\nroot[label",
        "mindmap\nroot[]",
        "mindmap\nroot(())",
        "mindmap\nroot[bang] trailing",
        "mindmap\na\nb",
        "mindmap\n    root\n  less",
        too_deep.as_str(),
    ] {
        assert!(
            render(source, &RenderOptions::default()).is_err(),
            "{source}"
        );
    }
}

#[test]
fn batch2_rejects_oversize_input_and_bounds_counts() {
    for header in ["gantt\n", "gitGraph\n", "mindmap\n"] {
        let mut oversized = String::from(header);
        while oversized.len() <= 70_000 {
            oversized.push_str("%% padding padding padding padding\n");
        }
        assert!(render(&oversized, &RenderOptions::default()).is_err());
    }

    let mut many_gantt = String::from("gantt\n");
    for index in 0..250 {
        many_gantt.push_str(&format!("T{index} :2026-01-05, 1d\n"));
    }
    assert!(render(&many_gantt, &RenderOptions::default()).is_err());

    let mut many_commits = String::from("gitGraph\n");
    for _ in 0..320 {
        many_commits.push_str("commit\n");
    }
    assert!(render(&many_commits, &RenderOptions::default()).is_err());

    let mut many_nodes = String::from("mindmap\nroot\n");
    for branch in 0..20 {
        many_nodes.push_str(&format!("  B{branch}\n"));
        for child in 0..25 {
            many_nodes.push_str(&format!("    N{branch}_{child}\n"));
        }
    }
    assert!(render(&many_nodes, &RenderOptions::default()).is_err());
}
