//! The parts of the Rust interface that the shared cases do not reach.

use piq_core::{
    parse_body, parse_frontmatter, BodyPart, Collection, Conditions, Constraint, Direction, Plan,
    Query, Value,
};
use serde_json::json;
use std::fs;

#[test]
fn builds_and_runs_a_query() {
    let dir = tempfile::tempdir().unwrap();
    for (name, n) in [("a", 1), ("b", 2), ("c", 3), ("d", 4)] {
        let text = format!("---\nn: {n}\nkind: note\n---\n");
        fs::write(dir.path().join(format!("{name}.md")), text).unwrap();
    }
    let not_a_note = "---\nn: 9\nkind: other\n---\n";
    fs::write(dir.path().join("e.md"), not_a_note).unwrap();

    let text = |text: &str| Constraint::equals(Value::String(text.into()));
    let query = Query::select(["params.id", "frontmatter.n"])
        .filter("kind", text("note"))
        .sort("frontmatter.n", Direction::Desc)
        .limit(2);
    let run = |query: &Query| {
        let collection = Collection::new(".", "{id}.md");
        Plan::new(dir.path(), &collection, query).unwrap().run()
    };
    let rows = run(&query).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows.to_json_documents(),
        r#"[{"params":{"id":"d"},"frontmatter":{"n":4}},{"params":{"id":"c"},"frontmatter":{"n":3}}]"#
    );

    let rows = run(&query.clone().scan("id", text("a"))).unwrap();
    assert_eq!(rows.len(), 1);

    // A second filter on the same field does not replace the first
    let rows = run(&query.clone().filter("kind", text("other"))).unwrap();
    assert!(rows.is_empty());
    let mut either = Query::select(["params.id"]).offset(1);
    either.add_scan(Conditions::Any(vec![
        Conditions::field("id", text("a")),
        Conditions::field("id", text("c")),
    ]));
    let rows = run(&either).unwrap();
    assert_eq!(rows.to_json_documents(), r#"[{"params":{"id":"c"}}]"#);

    // A wildcard replaces the fields beside it, in either order
    let expected = r#"[{"frontmatter":{"n":1,"kind":"note"},"params":{"id":"a"}}]"#;
    for select in [
        ["frontmatter.n", "params.id", "frontmatter.*"],
        ["frontmatter.*", "params.id", "frontmatter.n"],
    ] {
        let rows = run(&Query::select(select).scan("id", text("a"))).unwrap();
        assert_eq!(rows.to_json_documents(), expected);
    }

    fs::write(dir.path().join("f.md"), "---\nn: 1").unwrap();
    let error = run(&query).unwrap_err();
    assert!(error.to_string().contains("f.md"), "{error}");
}

#[test]
fn distinguishes_missing_from_unclosed_frontmatter() {
    for file in ["", "just a paragraph\n"] {
        assert_eq!(parse_frontmatter(file).unwrap(), None);
    }
    for file in ["---\n", "---\na: 1\n---draft: yes\n"] {
        let error = parse_frontmatter(file).unwrap_err();
        assert_eq!(error.message, "opening frontmatter fence is not closed");
    }
}

#[test]
fn reads_frontmatter_values() {
    for (yaml, expected) in [
        (
            "a: 1\nb: [x, \"y\", 2]\nc:\n  - d: 1\n    e: 2\n  - f",
            json!({"a":1, "b":["x","y",2], "c":[{"d":1,"e":2},"f"]}),
        ),
        (
            "t: |\n  a\n   b\n\n  c\nu: >-\n  a\n  b\n\n  c",
            json!({"t":"a\n b\n\nc\n", "u":"a b\nc"}),
        ),
        (
            "a: 'first \n  second  \n\n  third'\nb: \"x\\t  \n  y\"",
            json!({"a":"first second\nthird", "b":"x\t y"}),
        ),
        (
            "a: 'it''s'\nb: \"\\u00e9\\n\"\nc: 'it's'\nd: x # y\ne: {a: 1, b}",
            json!({"a":"it's", "b":"é\n", "c":"it's", "d":"x", "e":{"a":1,"b":null}}),
        ),
    ] {
        let file = format!("---\n{yaml}\n---\n");
        let fields = parse_frontmatter(&file).unwrap().unwrap();
        assert_eq!(fields.to_json(), expected.to_string(), "{yaml}");
    }
}

#[test]
fn converts_markdown_and_extracts_headings() {
    let markdown = "# A & b\n\n- x\n- y\n\n```js\nlet a = *1*\n```\n\n**b** _c_\nd ![i](u) [l](v)";
    let html = concat!(
        "<h1>A &amp; b</h1>\n<ul>\n<li>x</li>\n<li>y</li>\n</ul>\n",
        "<pre><code>let a = <em>1</em></code></pre>\n",
        r#"<p><strong>b</strong> <em>c</em><br>d <img src="u" alt="i"> <a href="v">l</a></p>"#,
    );
    assert_eq!(
        parse_body(markdown, &[BodyPart::Html]),
        Value::from(json!({"html":html}))
    );
    let headings = parse_body("# Hello, World!\r\n\r\n## A  B\n", &[BodyPart::Headings]);
    assert_eq!(
        headings,
        Value::from(json!({"headings":[
            {"depth":1, "text":"Hello, World!", "slug":"hello-world"},
            {"depth":2, "text":"A  B", "slug":"a-b"},
        ]}))
    );
}

#[test]
fn deeply_nested_values_do_not_overflow_the_stack() {
    let many = 20_000;
    let maps: String = (1..2_000)
        .map(|i| format!("{}a:\n", " ".repeat(i)))
        .collect();
    for value in [
        "[".repeat(many),
        "{a: ".repeat(many),
        "[a: ".repeat(many),
        format!("\n  {}", "- ".repeat(many)),
        format!("\n  {}", "- a: ".repeat(many)),
        format!("\n{maps}"),
    ] {
        let text = format!("---\nv: {value}\nw: 1\n---\n");
        let Some(Value::Object(fields)) = parse_frontmatter(&text).unwrap() else {
            panic!("frontmatter is an object");
        };
        assert!(fields.contains(&("w".into(), Value::Number(1.0))));
    }
}

#[test]
fn aliases_only_rename_the_flat_result() {
    use piq_core::{Keys, RecordPlan};
    let fields = ["params.id", "frontmatter.a=b"].map(String::from);
    for paths in [
        ["id=params.id", "frontmatter.a=b"],
        ["frontmatter.a=b", "id=params.id"],
    ] {
        let plan = RecordPlan::new(&fields, &Query::select(paths), false).unwrap();
        let rows = plan
            .run(r#"[{"params":{"id":"a"},"frontmatter":{"a=b":1}}]"#)
            .unwrap();
        let parse = |s: String| serde_json::from_str::<serde_json::Value>(&s).unwrap();
        assert_eq!(
            parse(rows.to_json_documents()),
            serde_json::json!([{"params":{"id":"a"},"frontmatter":{"a=b":1}}])
        );
        assert_eq!(
            parse(rows.to_json(Keys::Name)),
            serde_json::json!([{"id":"a","a=b":1}])
        );
    }
    for paths in [
        ["x=params.id", "x=frontmatter.a=b"],
        ["x=params.*", "frontmatter.a=b"],
    ] {
        assert!(RecordPlan::new(&fields, &Query::select(paths), false).is_err());
    }
}

#[test]
fn repeated_selections_and_wildcards_are_order_independent() {
    use piq_core::{Keys, Rows};
    for paths in [
        ["params.id", "params.id", "x=frontmatter.title"],
        ["x=frontmatter.title", "params.id", "params.id"],
    ] {
        let query = Query::select(paths);
        query.check_selection(Keys::Path).unwrap();
        query.check_selection(Keys::Name).unwrap();
    }
    assert!(Query::select(["x=a=params.id"])
        .check_selection(Keys::Path)
        .is_err());
    let query = Query::select(["x=params.id", "frontmatter.*"]);
    query.check_selection(Keys::Path).unwrap();
    let docs = [serde_json::json!({"params":{"id":"a"},"frontmatter":{"x":2}})];
    assert!(Rows::from_documents(&query.select, &docs)
        .check_expanded_names()
        .is_err());
    let aliases = Query::select(["x=params.id", "y=params.id"]);
    let rows = Rows::from_documents(&aliases.select, &docs);
    assert_eq!(rows.to_json_documents(), r#"[{"params":{"id":"a"}}]"#);
    assert_eq!(rows.to_json(Keys::Name), r#"[{"x":"a","y":"a"}]"#);
}

#[test]
fn record_errors_distinguish_data_from_syntax() {
    use piq_core::RecordPlan;
    let query = serde_json::from_str(r#"{"aggregates":[{"avg":"params.n"}]}"#).unwrap();
    let plan = RecordPlan::new(&["params.n".into()], &query, false).unwrap();
    let error = plan.run(r#"[{"params":{"n":"1"}}]"#).unwrap_err();
    assert_eq!(error.message, "avg of 'params.n' requires numeric values");
    assert!(plan
        .run("[")
        .unwrap_err()
        .message
        .starts_with("Invalid records:"));
}
