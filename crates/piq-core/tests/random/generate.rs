//! Makes documents and queries.
//!
//! Each value is generated together with the text that a file has for it, so
//! that tests know what a document contains without parsing it.

use crate::reference::composed;
use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;
use proptest::sample::{select, subsequence};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use tempfile::TempDir;

#[derive(Debug, Clone)]
pub struct Scenario {
    pub collection: Collection,
    pub queries: Vec<Value>,
    pub threads: usize,
}

#[derive(Debug, Clone)]
pub struct Collection {
    pub template: &'static Template,
    pub documents: Vec<Document>,
}

/// A path pattern and its meaning, written by hand as a regex.
#[derive(Debug)]
pub struct Template {
    pub pattern: &'static str,
    pub regex: &'static str,
    pub params: &'static [&'static str],
    /// Paths that use the params, where `0`, `1` and `2` stand for values
    paths: &'static [&'static str],
}

const TEMPLATES: &[Template] = &[
    Template {
        pattern: "{slug}.md",
        regex: r"^(?<slug>[^/]+?)\.md$",
        params: &["slug"],
        paths: &["0.md", "0-1.md"],
    },
    Template {
        pattern: "{year}/{slug}.md",
        regex: r"^(?<year>[^/]+?)/(?<slug>[^/]+?)\.md$",
        params: &["year", "slug"],
        paths: &["0/1.md", "0/1-2.md"],
    },
    Template {
        pattern: "posts/{year}/{month}/{slug}.md",
        regex: r"^posts/(?<year>[^/]+?)/(?<month>[^/]+?)/(?<slug>[^/]+?)\.md$",
        params: &["year", "month", "slug"],
        paths: &["posts/0/1/2.md"],
    },
    Template {
        pattern: "{year}/{date}< {time}> - {slug}.md",
        regex: r"^(?<year>[^/]+?)/(?<date>[^/]+?)(?: (?<time>[^/]+?))? - (?<slug>[^/]+?)\.md$",
        params: &["year", "date", "time", "slug"],
        paths: &["0/1 - 2.md", "0/1 2 - 0.md"],
    },
    Template {
        pattern: "<{year}/>{slug}<.{lang}>.md",
        regex: r"^(?:(?<year>[^/]+?)/)?(?<slug>[^/]+?)(?:\.(?<lang>[^/]+?))?\.md$",
        params: &["year", "slug", "lang"],
        paths: &["0/1.2.md", "0/1.md", "1.2.md", "0.md"],
    },
    Template {
        pattern: "{year:[0-9]+}/{slug}.md",
        regex: r"^(?<year>[0-9]+)/(?<slug>[^/]+?)\.md$",
        params: &["year", "slug"],
        paths: &["0/1.md"],
    },
    Template {
        pattern: "{kind:(a|b)(-b)?}/{slug}.md",
        regex: r"^(?<kind>(?:a|b)(?:-b)?)/(?<slug>[^/]+?)\.md$",
        params: &["kind", "slug"],
        paths: &["0/1.md"],
    },
    Template {
        pattern: "v{n:[0-9]*}/{date}/{slug}.md",
        regex: r"^v(?<n>[0-9]*)/(?<date>[^/]+?)/(?<slug>[^/]+?)\.md$",
        params: &["n", "date", "slug"],
        paths: &["v0/1/2.md", "v/1/2.md"],
    },
    Template {
        pattern: "v{n:[0-9]*}/{slug}.md",
        regex: r"^v(?<n>[0-9]*)/(?<slug>[^/]+?)\.md$",
        params: &["n", "slug"],
        paths: &["v0/1.md", "v/1.md"],
    },
    Template {
        pattern: "{a:.+}</{b}>/{slug}.md",
        regex: r"^(?<a>.+)(?:/(?<b>[^/]+?))?/(?<slug>[^/]+?)\.md$",
        params: &["a", "b", "slug"],
        paths: &["0/1/2.md", "0/1.md"],
    },
    Template {
        pattern: "posts<{n:[0-9]*}>/{slug}.md",
        regex: r"^posts(?:(?<n>[0-9]*))?/(?<slug>[^/]+?)\.md$",
        params: &["n", "slug"],
        paths: &["posts0/1.md", "posts/1.md"],
    },
    Template {
        pattern: "<{lang}/>{year}/{slug}.md",
        regex: r"^(?:(?<lang>[^/]+?)/)?(?<year>[^/]+?)/(?<slug>[^/]+?)\.md$",
        params: &["lang", "year", "slug"],
        paths: &["0/1/2.md", "0/1.md"],
    },
    // The param's regex can match `/`, but files are only listed as deep as the
    // pattern goes. The subject is then always a file name, so the regex here
    // does not let it contain `/`
    Template {
        pattern: "{year}/{subject:.+}.md",
        regex: r"^(?<year>[^/]+?)/(?<subject>[^/]+)\.md$",
        params: &["year", "subject"],
        paths: &["0/1.md", "0/1.2.md"],
    },
    Template {
        pattern: "{a}-{b}/{slug}.md",
        regex: r"^(?<a>[^/]+?)-(?<b>[^/]+?)/(?<slug>[^/]+?)\.md$",
        params: &["a", "b", "slug"],
        paths: &["0-1/2.md", "0-1-2/0.md"],
    },
    Template {
        pattern: "{year}/<{month}/>{slug}.md",
        regex: r"^(?<year>[^/]+?)/(?:(?<month>[^/]+?)/)?(?<slug>[^/]+?)\.md$",
        params: &["year", "month", "slug"],
        paths: &["0/1/2.md", "0/1.md"],
    },
    Template {
        pattern: "in-{box}/{date}< {time}>/{slug}.md",
        regex: r"^in-(?<box>[^/]+?)/(?<date>[^/]+?)(?: (?<time>[^/]+?))?/(?<slug>[^/]+?)\.md$",
        params: &["box", "date", "time", "slug"],
        paths: &[
            "in-0/1/2.md",
            "in-0/1 2/0.md",
            "in-0 1/2 1/0.md",
            "0/1/2.md",
        ],
    },
];

const NAMES: &[&str] = &[
    "2023", "2024", "9", "10", "a", "b", "B", "a-b", "x y", "é", "É", "🎉", "ﬀ", "[x]", "a.b",
    ".hidden", "readme", "n\u{303}", "0x10", "1e1", "Art a", "party", "a日b", "e\u{301}", "in-a",
];

pub const FIELDS: &[&str] = &["title", "n", "tags", "v"];

/// Values that need no quotes, and quoted ones that would otherwise not be
/// strings.
const STRINGS: &[(&str, &str)] = &[
    ("Hello", "Hello"),
    ("hello", "hello"),
    ("HELLO world", "HELLO world"),
    ("a:b#c", "a:b#c"),
    ("it's \"x\"\n", "\"it's \\\"x\\\"\\n\""),
    ("it's", "'it''s'"),
    ("é", "é"),
    ("É", "'É'"),
    ("🎉", "🎉"),
    ("❤\u{fe0f}a e\u{301}a", "❤\u{fe0f}a e\u{301}a"),
    ("ﬀ", "ﬀ"),
    ("5a", "5a"),
    ("10a", "10a"),
    ("10", "\"10\""),
    ("9", "'9'"),
    ("true", "\"true\""),
    ("null", "'null'"),
    ("", "\"\""),
    (" padded ", "\" padded \""),
    ("[x]", "'[x]'"),
    ("party art", "party art"),
    ("ba a a", "ba a a"),
    ("日本art", "日本art"),
    ("e\u{301}", "e\u{301}"),
];

const NUMBERS: &[(f64, &str)] = &[
    (9.0, "9"),
    (10.0, "10"),
    (100.0, "1e2"),
    (-3.0, "-3"),
    (1.5, "1.5"),
    (0.5, ".5"),
    (31.0, "0x1F"),
    (5.0, "+5"),
    (0.0, "0"),
    (1e21, "1e21"),
];

#[derive(Debug, Clone)]
pub struct Document {
    pub path: String,
    /// Whether the file has no frontmatter block
    is_plain: bool,
    /// Names may repeat. A field without a value is `None`
    pub fields: Vec<(&'static str, Option<Value>, String)>,
    /// The length of an extra field, which moves the others in the file
    padding: Option<usize>,
    crlf: bool,
    byte_order_mark: bool,
    blank_lines: usize,
    pub body: String,
}

impl Document {
    pub fn text(&self) -> String {
        let mut yaml = String::new();
        if !self.is_plain {
            yaml += "---\n";
            if let Some(length) = self.padding {
                yaml += &format!("padding: {}\n", "é".repeat(length / 2));
            }
            for (name, _, text) in &self.fields {
                yaml += &format!("{name}:{text}\n");
            }
            yaml += "---\n";
        }
        yaml += &"\n".repeat(self.blank_lines);
        if self.crlf {
            yaml = yaml.replace('\n', "\r\n");
        }
        let mark = if self.byte_order_mark { "\u{feff}" } else { "" };
        format!("{mark}{yaml}{}", self.body)
    }

    /// Returns the frontmatter as the spec defines it.
    pub fn frontmatter(&self) -> Map<String, Value> {
        let mut found = Map::new();
        if self.is_plain {
            return found;
        }
        if let Some(length) = self.padding {
            found.insert("padding".into(), json!("é".repeat(length / 2)));
        }
        for (name, value, _) in &self.fields {
            if let (Some(value), false) = (value, found.contains_key(*name)) {
                found.insert((*name).into(), value.clone());
            }
        }
        found
    }
}

impl Collection {
    pub fn write(&self) -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        for document in &self.documents {
            let path = dir.path().join(&document.path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, document.text()).unwrap();
        }
        dir
    }
}

pub fn scenario() -> impl Strategy<Value = Scenario> {
    (0..TEMPLATES.len()).prop_flat_map(|index| {
        let template = &TEMPLATES[index];
        (
            vec(document(template), 0..60),
            vec(query(template.params), 1..8),
            select(vec![1, 4]),
            prop::bool::weighted(0.2),
        )
            .prop_map(move |(mut documents, mut queries, threads, has_plain)| {
                // A file without frontmatter is an error when anything other than
                // the search needs the frontmatter
                match has_plain {
                    true => queries.iter_mut().for_each(remove_frontmatter),
                    false => documents.iter_mut().for_each(|d| d.is_plain = false),
                }
                Scenario {
                    collection: Collection {
                        template,
                        documents: without_conflicts(documents),
                    },
                    queries,
                    threads,
                }
            })
    })
}

/// Leaves only the search to look in the frontmatter.
fn remove_frontmatter(query: &mut Value) {
    let is_kept = |path: &Value| !path.as_str().unwrap().starts_with("frontmatter.");
    query["filter"] = json!({});
    query["select"].as_array_mut().unwrap().retain(is_kept);
    let sort = query["sort"].as_array_mut().unwrap();
    sort.retain(|key| is_kept(&key["path"]));
    let has_sort = !sort.is_empty();
    if let Some(unique) = query.get_mut("limitBy") {
        unique["fields"].as_array_mut().unwrap().retain(is_kept);
        if unique["fields"].as_array().unwrap().is_empty() || !has_sort {
            query.as_object_mut().unwrap().remove("limitBy");
        }
    }
}

/// Drops documents that some file systems cannot store beside the others,
/// because their paths differ only in case or in the form of their accents, or a
/// file has a directory's name.
fn without_conflicts(documents: Vec<Document>) -> Vec<Document> {
    let key = |name: &str| composed(name).to_lowercase();
    let mut names: HashMap<String, String> = HashMap::new();
    let mut files: HashSet<String> = HashSet::new();
    let mut kept = vec![];
    for document in documents {
        let path = &document.path;
        let parents: Vec<&str> = path.match_indices('/').map(|(at, _)| &path[..at]).collect();
        let fits = !names.contains_key(&key(path))
            && parents.iter().all(|parent| {
                let key = key(parent);
                !files.contains(&key) && names.get(&key).is_none_or(|name| name == parent)
            });
        if fits {
            for name in parents.into_iter().chain([path.as_str()]) {
                names.insert(key(name), name.to_owned());
            }
            files.insert(key(path));
            kept.push(document);
        }
    }
    kept
}

fn path(template: &'static Template) -> impl Strategy<Value = String> {
    let shapes = [template.paths, &["0", "0/1.txt", "1/0/2.md", "2.md"]].concat();
    let matching = template.paths.len();
    let shape = prop_oneof![
        9 => 0..matching,
        1 => matching..shapes.len(),
    ];
    (shape, vec(select(NAMES), 3)).prop_map(move |(shape, names)| {
        let digit = |c: char| c.to_digit(10).map(|i| names[i as usize]);
        shapes[shape]
            .chars()
            .map(|c| digit(c).map_or_else(|| c.to_string(), str::to_owned))
            .collect()
    })
}

fn document(template: &'static Template) -> impl Strategy<Value = Document> {
    (
        path(template),
        vec((select(FIELDS), field()), 0..6),
        // Around the size of the engine's first read, which is 8192 bytes
        option::weighted(0.1, 8000usize..8300),
        any::<(bool, bool)>(),
        0usize..3,
        body(),
        any::<bool>(),
    )
        .prop_map(
            |(path, fields, padding, (crlf, mark), blank_lines, body, is_plain)| Document {
                path,
                // A body that starts with a fence would be read as frontmatter
                is_plain: is_plain && !body.trim_start_matches('\n').starts_with("---"),
                fields: fields
                    .into_iter()
                    .map(|(name, (v, t))| (name, v, t))
                    .collect(),
                padding,
                crlf,
                byte_order_mark: mark,
                blank_lines,
                body: body.trim_start_matches('\n').to_owned(),
            },
        )
}

/// Short lines of syntax and single letters, or the texts that fields have.
fn body() -> impl Strategy<Value = String> {
    let texts = vec(select(STRINGS), 1..4).prop_map(|texts| {
        let texts: Vec<&str> = texts.into_iter().map(|(text, _)| text).collect();
        texts.join(" ")
    });
    prop_oneof![
        2 => "[a-c#*` -]{0,3}(\n[a-c#*` -]{0,5}){0,3}",
        1 => texts,
    ]
}

/// Words and phrases, which can touch each other as in `"a b"c`.
fn search() -> impl Strategy<Value = String> {
    let term = select(
        &[
            "a",
            "A",
            "b",
            "c",
            "art",
            "HELLO",
            "world",
            "hello world",
            "a a",
            "a b",
            "a\nb",
            "a \n b",
            " a",
            "a ",
            "\na b ",
            "x y",
            "é",
            "É",
            "e\u{301}",
            "ñ",
            "N\u{303}",
            "2024",
            "10",
            "true",
            "日",
            "本",
            "🎉",
            "❤",
            "-",
            "*",
            "#",
            "a:b#c",
        ][..],
    );
    let term = (term, any::<bool>()).prop_map(|(term, quoted)| {
        match quoted || term.contains([' ', '\n']) {
            true => format!("\"{term}\""),
            false => format!("{term} "),
        }
    });
    vec(term, 1..4).prop_map(|terms| terms.concat())
}

fn scalar() -> impl Strategy<Value = (Value, String)> {
    prop_oneof![
        4 => select(STRINGS).prop_map(|(value, text)| (json!(value), text.to_owned())),
        4 => select(NUMBERS).prop_map(|(value, text)| (json!(value), text.to_owned())),
        1 => any::<bool>().prop_map(|b| (json!(b), b.to_string())),
        1 => select(&["null", "~"][..]).prop_map(|text| (Value::Null, text.to_owned())),
    ]
}

/// Returns a value and the text that follows the key's colon.
fn field() -> impl Strategy<Value = (Option<Value>, String)> {
    let list = vec(scalar(), 0..4);
    let lines = vec(select(&["one", "two: 2", "  - three", "---x"][..]), 2..4);
    prop_oneof![
        6 => scalar().prop_map(|(value, text)| (Some(value), format!(" {text}"))),
        1 => scalar().prop_map(|(value, text)| (Some(value), format!(" {text} # note"))),
        1 => Just((None, String::new())),
        1 => vec((select(FIELDS), scalar()), 1..3).prop_map(|entries| {
            let mut value = Map::new();
            let mut text = String::new();
            for (name, (item, item_text)) in entries {
                if !value.contains_key(name) {
                    value.insert(name.into(), item);
                    text += &format!("\n  {name}: {item_text}");
                }
            }
            (Some(Value::Object(value)), text)
        }),
        2 => (list, any::<bool>()).prop_map(|(items, block)| {
            let (values, texts): (Vec<Value>, Vec<String>) = items.into_iter().unzip();
            let text = if block && !texts.is_empty() {
                texts.iter().map(|t| format!("\n  - {t}")).collect()
            } else {
                format!(" [{}]", texts.join(", "))
            };
            (Some(Value::Array(values)), text)
        }),
        1 => lines.prop_map(|lines| {
            // The first line sets the indent that the others lose
            let lines: Vec<&str> = std::iter::once("first").chain(lines).collect();
            let text: String = lines.iter().map(|line| format!("\n  {line}")).collect();
            (Some(json!(lines.join("\n"))), format!(" |-{text}"))
        }),
    ]
}

fn constraint(value: BoxedStrategy<Value>) -> impl Strategy<Value = Value> {
    let part = select(&["", "a", "A", "0", "2", "hel", "É", "é", "🎉", "-"][..]);
    let word = select(
        &[
            "a", "A", "b", "art", "hello", "a-b", "x y", "é", "É", "e", "2024", "10", "日", "本",
            "-", "🎉", "❤", "ñ", "a a",
        ][..],
    );
    let text_bound = select(&["", "10", "2024", "B", "a", "b", "é", "ñ", "🎉", "ﬀ"][..]);
    let number_bound = select(&[-3.0, 0.0, 1.5, 9.0, 10.0, 16.0, 2024.0][..]);
    let test = prop_oneof![
        4 => value.clone(),
        2 => (value.clone(), any::<bool>())
            .prop_map(|(value, ignore_case)| json!({ "equals": value, "ignoreCase": ignore_case })),
        2 => (part, any::<bool>())
            .prop_map(|(text, ignore_case)| json!({ "contains": text, "ignoreCase": ignore_case })),
        3 => (word, any::<bool>())
            .prop_map(|(text, ignore_case)| json!({ "word": text, "ignoreCase": ignore_case })),
        2 => (vec(value, 0..4), any::<bool>())
            .prop_map(|(values, ignore_case)| json!({ "in": values, "ignoreCase": ignore_case })),
        1 => any::<bool>().prop_map(|exists| json!({ "exists": exists })),
        2 => range(text_bound.prop_map(|bound| json!(bound))),
        2 => range(number_bound.prop_map(|bound| json!(bound))),
    ];
    (test, prop_oneof![6 => Just(0), 3 => Just(1), 1 => Just(2)])
        .prop_map(|(test, nots)| (0..nots).fold(test, |inner, _| json!({ "not": inner })))
}

fn range(bound: impl Strategy<Value = Value> + Clone) -> impl Strategy<Value = Value> {
    let lower = (select(&["gt", "gte"][..]), bound.clone());
    let upper = (select(&["lt", "lte"][..]), bound);
    prop_oneof![
        lower
            .clone()
            .prop_map(|(name, bound)| json!({ name: bound })),
        upper
            .clone()
            .prop_map(|(name, bound)| json!({ name: bound })),
        (lower, upper).prop_map(|((gt, a), (lt, b))| json!({ gt: a, lt: b })),
    ]
}

/// Returns an object of fields, or a group. Each object in a group has a
/// constraint, because an item of `any` without one is an error.
fn conditions(
    names: &'static [&'static str],
    constraint: impl Strategy<Value = Value> + 'static,
    max_fields: usize,
) -> impl Strategy<Value = Value> {
    let entry = (select(names), constraint).boxed();
    let fields = |entries: Vec<(&'static str, Value)>| -> Map<String, Value> {
        entries.into_iter().map(|(k, v)| (k.into(), v)).collect()
    };
    // Null places no constraint in a scan
    let is_null = |c: &Value| c.is_null() || c.get("equals").is_some_and(Value::is_null);
    let item = vec(entry.clone(), 1..3).prop_map(move |entries| {
        let mut item = fields(entries);
        if item.values().all(is_null) {
            for constraint in item.values_mut() {
                *constraint = json!({ "not": null });
            }
        }
        Value::Object(item)
    });
    let group = item.prop_recursive(2, 8, 3, |item| {
        (select(&["any", "all"][..]), vec(item, 1..4))
            .prop_map(|(name, items)| json!({ name: items }))
    });
    prop_oneof![
        2 => vec(entry, 0..=max_fields).prop_map(move |entries| Value::Object(fields(entries))),
        1 => group,
    ]
}

fn query(params: &'static [&'static str]) -> impl Strategy<Value = Value> {
    let param_value = prop_oneof![
        8 => select(NAMES).prop_map(|name| json!(name)),
        1 => Just(json!("ñ")),
        1 => select(&[9, 10, 2024][..]).prop_map(|n| json!(n)),
        1 => Just(Value::Null),
    ];
    let paths: Vec<String> = params
        .iter()
        .map(|p| format!("params.{p}"))
        .chain(FIELDS.iter().map(|f| format!("frontmatter.{f}")))
        .chain(["file.path", "body.raw", "params.missing"].map(String::from))
        .collect();
    let first_param = format!("params.{}", params[0]);
    let sort_path = prop_oneof![
        3 => Just(first_param),
        7 => select(paths.clone()),
    ];
    // Unique fields cannot have a param that is not in the pattern. Params are chosen
    // more often, as several documents often have the same value for them
    let is_known = |path: &&String| *path != "params.missing";
    let unique_path = prop_oneof![
        select(paths[..params.len()].to_vec()),
        select(paths.iter().filter(is_known).cloned().collect::<Vec<_>>()),
    ];
    let selectable: Vec<String> = paths
        .into_iter()
        .chain(["params.*", "frontmatter.*", "file.*", "body.*"].map(String::from))
        .collect();
    let some = 1..selectable.len();
    (
        conditions(params, constraint(param_value.boxed()), 2),
        conditions(FIELDS, constraint(scalar().prop_map(|(v, _)| v).boxed()), 1),
        subsequence(selectable, some),
        vec((sort_path, select(&["asc", "desc"][..])), 0..4),
        prop_oneof![
            4 => Just(None),
            6 => (0usize..6).prop_map(Some),
            2 => (6usize..40).prop_map(Some),
            1 => Just(Some(usize::MAX)),
        ],
        prop_oneof![
            4 => Just(None),
            4 => (0usize..6).prop_map(Some),
            2 => (6usize..40).prop_map(Some),
            1 => Just(Some(usize::MAX)),
        ],
        option::weighted(0.25, search()),
        option::weighted(0.4, vec(unique_path, 1..3)),
    )
        .prop_map(
            |(scan, filter, select, sort, limit, offset, search, unique)| {
                let sort: Vec<Value> = sort
                    .into_iter()
                    .map(|(path, direction)| json!({ "path": path, "direction": direction }))
                    .collect();
                let mut query = json!({
                    "scan": scan,
                    "filter": filter,
                    "select": select,
                    "sort": sort,
                });
                if let Some(unique) =
                    unique.filter(|_| !query["sort"].as_array().unwrap().is_empty())
                {
                    if !unique.is_empty() {
                        query["limitBy"] = json!({"fields":unique,"limit":1+select.len()%3});
                    }
                }
                if let Some(search) = search {
                    query["search"] = json!(search);
                }
                if let Some(limit) = limit {
                    query["limit"] = json!(limit);
                }
                if let Some(offset) = offset {
                    query["offset"] = json!(offset);
                }
                query
            },
        )
}
