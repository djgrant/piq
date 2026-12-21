//! Tests how the command finds, generates and caches a project's config.
//!
//! The generators here are shell scripts, as the rules must not depend on any
//! one language. Each logs its runs, so the tests can count them. On Windows,
//! the shell comes with Git.

use serde_json::json;
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

struct Project {
    dir: TempDir,
}

/// A manifest for the project's documents, with the given extra fields.
fn manifest(extra: &str) -> String {
    format!(
        r#"{{"version":1,{extra}"collections":{{"docs":{{"base":"docs","path":"{{id}}.md"}}}}}}"#
    )
}

impl Project {
    /// Creates a project whose generator runs a shell script.
    fn new(script: &str) -> Self {
        let project = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        fs::create_dir(project.path("docs")).unwrap();
        // Creating this later would count as a change to the directory
        fs::write(project.path("runs.log"), "").unwrap();
        project.write("docs/a.md", "---\nn: 1\n---\n");
        project.write(
            "piq.json",
            r#"{"generator":{"command":["sh","generate.sh"]}}"#,
        );
        project.write("generate.sh", &format!("echo run >> runs.log\n{script}"));
        project
    }

    fn with_manifest(extra: &str) -> Self {
        Self::new(&format!(
            "cat > \"$PIQ_OUTPUT\" <<'END'\n{}\nEND",
            manifest(extra)
        ))
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Writes a file, and waits. Manifests are not saved when an input has only
    /// just changed.
    fn write(&self, name: &str, text: &str) {
        fs::write(self.path(name), text).unwrap();
        std::thread::sleep(Duration::from_millis(30));
    }

    fn piq(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_piq"));
        command
            .args(args)
            .current_dir(self.dir.path())
            .env("PIQ_CACHE_DIR", self.path("cache"))
            .env_remove("PIQ_TEST_VALUE");
        command
    }

    /// Runs a query that must succeed, and returns how often the generator has
    /// run so far.
    fn query(&self, configure: impl Fn(&mut Command) -> &mut Command) -> usize {
        let mut command = self.piq(&["docs", "--select", "params.id", "--raw"]);
        let output = configure(&mut command).output().unwrap();
        assert_eq!(text(&output.stdout), "a\n", "{}", text(&output.stderr));
        fs::read_to_string(self.path("runs.log"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    fn error(&self) -> String {
        let output = self
            .piq(&["docs", "--select", "params.id"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        text(&output.stderr)
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn reuses_the_manifest_until_a_file_changes() {
    let project = Project::with_manifest(r#""inputs":[{"type":"file","path":"schema.txt"}],"#);
    project.write("schema.txt", "one");
    assert_eq!(project.query(|c| c), 1);
    assert_eq!(project.query(|c| c), 1);

    project.write("schema.txt", "two, which is longer");
    assert_eq!(project.query(|c| c), 2);
    assert_eq!(project.query(|c| c), 2);

    fs::remove_file(project.path("schema.txt")).unwrap();
    assert_eq!(project.query(|c| c), 3);
}

#[test]
fn notices_a_file_that_did_not_exist_before() {
    let project = Project::with_manifest(r#""inputs":[{"type":"file","path":"later.txt"}],"#);
    assert_eq!(project.query(|c| c), 1);
    assert_eq!(project.query(|c| c), 1);
    project.write("later.txt", "");
    assert_eq!(project.query(|c| c), 2);
}

#[test]
fn the_config_file_is_always_an_input() {
    let project = Project::with_manifest(r#""inputs":[{"type":"env","name":"PIQ_TEST_VALUE"}],"#);
    assert_eq!(project.query(|c| c), 1);
    project.write(
        "piq.json",
        r#"{ "generator": { "command": ["sh", "generate.sh"] } }"#,
    );
    assert_eq!(project.query(|c| c), 2);
}

#[test]
fn reuses_the_manifest_until_an_environment_variable_changes() {
    let project = Project::with_manifest(r#""inputs":[{"type":"env","name":"PIQ_TEST_VALUE"}],"#);
    assert_eq!(project.query(|c| c), 1);
    assert_eq!(project.query(|c| c), 1);
    // Set but empty is different from not set
    assert_eq!(project.query(|c| c.env("PIQ_TEST_VALUE", "")), 2);
    assert_eq!(project.query(|c| c.env("PIQ_TEST_VALUE", "secret")), 3);
    assert_eq!(project.query(|c| c.env("PIQ_TEST_VALUE", "secret")), 3);

    for entry in fs::read_dir(project.path("cache")).unwrap() {
        let saved = fs::read_to_string(entry.unwrap().path()).unwrap();
        assert!(
            !saved.contains("secret"),
            "the cache must not hold environment values"
        );
    }
}

#[test]
fn never_reuses_a_manifest_it_cannot_check() {
    let unknown_inputs = Project::with_manifest("");
    assert_eq!(unknown_inputs.query(|c| c), 1);
    assert_eq!(unknown_inputs.query(|c| c), 2);

    let uncacheable = Project::with_manifest(
        r#""inputs":[{"type":"file","path":"piq.json"}],"uncacheable":"it uses the date","#,
    );
    assert_eq!(uncacheable.query(|c| c), 1);
    assert_eq!(uncacheable.query(|c| c), 2);
}

#[test]
fn does_not_save_a_manifest_when_an_input_changed_while_it_was_made() {
    let project = Project::new(&format!(
        "echo changed > schema.txt\ncat > \"$PIQ_OUTPUT\" <<'END'\n{}\nEND",
        manifest(r#""inputs":[{"type":"file","path":"schema.txt"}],"#)
    ));
    assert_eq!(project.query(|c| c), 1);
    assert_eq!(project.query(|c| c), 2);
}

/// The old and the new file have the same size, and the new one has an older
/// modified time, so only its change time shows that it was replaced.
#[test]
fn does_not_save_a_manifest_when_an_older_file_replaced_an_input_while_it_was_made() {
    let project = Project::new(&format!(
        "if [ -e older.txt ]; then mv older.txt schema.txt; fi\n\
         cat > \"$PIQ_OUTPUT\" <<'END'\n{}\nEND",
        manifest(r#""inputs":[{"type":"file","path":"schema.txt"}],"#)
    ));
    project.write("schema.txt", "one");
    project.write("older.txt", "two");
    fs::File::options()
        .write(true)
        .open(project.path("older.txt"))
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(60))
        .unwrap();

    assert_eq!(project.query(|c| c), 1);
    assert_eq!(
        fs::read_to_string(project.path("schema.txt")).unwrap(),
        "two"
    );
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(project.query(|c| c), 2);
    assert_eq!(project.query(|c| c), 2);
}

#[test]
fn no_cache_always_runs_the_generator() {
    let project = Project::with_manifest(r#""inputs":[{"type":"file","path":"piq.json"}],"#);
    assert_eq!(project.query(|c| c), 1);
    assert_eq!(project.query(|c| c.arg("--no-cache")), 2);
    assert_eq!(project.query(|c| c), 2);
}

#[test]
fn works_without_a_usable_cache() {
    let project = Project::with_manifest(r#""inputs":[{"type":"file","path":"piq.json"}],"#);
    // A directory cannot be created inside a file
    let unusable = project.path("runs.log").join("cache");
    assert_eq!(project.query(|c| c.env("PIQ_CACHE_DIR", &unusable)), 1);

    assert_eq!(project.query(|c| c), 2);
    for entry in fs::read_dir(project.path("cache")).unwrap() {
        fs::write(entry.unwrap().path(), "not json").unwrap();
    }
    assert_eq!(project.query(|c| c), 3);
}

#[test]
fn what_a_generator_prints_does_not_mix_with_results() {
    let project = Project::new(&format!(
        "echo chatter\ncat > \"$PIQ_OUTPUT\" <<'END'\n{}\nEND",
        manifest("")
    ));
    let output = project
        .piq(&["docs", "--select", "params.id", "--raw"])
        .output()
        .unwrap();
    assert_eq!(
        (text(&output.stdout), text(&output.stderr)),
        ("a\n".into(), "chatter\n".into())
    );
}

#[test]
fn explains_generator_failures() {
    let status = if cfg!(windows) {
        "exit code: 3"
    } else {
        "exit status: 3"
    };
    assert!(Project::new("exit 3").error().contains(status));
    assert!(Project::new("")
        .error()
        .contains("did not write any output"));
    assert!(Project::new(r#"echo '{"version":99}' > "$PIQ_OUTPUT""#)
        .error()
        .contains("version 99 is not supported"));
    assert!(Project::new(
        r#"echo '{"version":1,"collections":{"docs":{"base":"docs"}}}' > "$PIQ_OUTPUT""#
    )
    .error()
    .contains("missing field `path`"));

    let missing = Project::with_manifest("");
    missing.write(
        "piq.json",
        r#"{"generator":{"command":["piq-no-such-program"]}}"#,
    );
    assert!(missing.error().contains("cannot run `piq-no-such-program`"));
}

#[test]
fn explains_invalid_json_configs() {
    let project = Project::with_manifest("");
    for config in ["{}", r#"{"generator":{"command":[]}}"#] {
        project.write("piq.json", config);
        assert!(project
            .error()
            .contains("expected either `collections` or `generator.command`"));
    }
    project.write(
        "piq.json",
        r#"{"collections":{"docs":{"base":"docs","pth":"x"}}}"#,
    );
    assert!(project.error().contains("unknown field `pth`"));
}

#[test]
fn a_generator_can_answer_queries_itself() {
    let project = Project::new(
        r#"if [ -n "$PIQ_QUERY" ]; then
             printf %s "$PIQ_QUERY" > query.json
             echo '{"rows":[{"params":{"id":"x"},"frontmatter":{"n":1,"m":null}}]}' > "$PIQ_OUTPUT"
           else
             echo '{"version":1,"collections":{"docs":{"host":"it is in a database",
               "scan":["id"],"filter":["n",{"name":"m","type":"string","optional":true}],
               "select":["params.id","frontmatter.*"]}}}' > "$PIQ_OUTPUT"
           fi"#,
    );
    let run = |args: &[&str]| {
        let output = project.piq(args).output().unwrap();
        (text(&output.stdout), text(&output.stderr))
    };
    let query = [
        "docs",
        "--scan",
        "id:ieq=X",
        "--sort",
        "params.id:desc",
        "--limit",
        "3",
    ];
    let (rows, _) = run(&[&query[..], &["--select", "params.id,frontmatter.*"]].concat());
    assert_eq!(rows, "{\"id\":\"x\",\"n\":1,\"m\":null}\n");
    let request: serde_json::Value =
        serde_json::from_slice(&fs::read(project.path("query.json")).unwrap()).unwrap();
    assert_eq!(
        request,
        json!({ "collection": "docs", "query": {
            "scan": { "id": { "equals": "X", "ignoreCase": true } },
            "filter": {},
            "select": ["params.id", "frontmatter.*"],
            "sort": [{ "path": "params.id", "direction": "desc" }],
            "limit": 3,
        }})
    );

    assert_eq!(
        run(&["docs", "--schema"]).0,
        "docs\n  scan:   id\n  filter: n, m\n  select: params.id, frontmatter.*\n\n\
         fields:\n  n\n  m  string, optional\n"
    );
    assert!(run(&["docs", "--select", "params.ix"])
        .1
        .contains("Unknown select path 'params.ix'"));
}

/// Versions of `piqit` from before searches reject a key that they do not know, so
/// the key is missing from a query without a search.
#[test]
fn a_generator_receives_a_search() {
    let project = Project::new(
        r#"if [ -n "$PIQ_QUERY" ]; then
             printf %s "$PIQ_QUERY" > query.json
             echo '{"rows":[]}'
           else
             echo '{"version":1,"collections":{"docs":{"host":"it is in a database"}}}'
           fi > "$PIQ_OUTPUT""#,
    );
    for (flags, expected) in [
        (vec![], None),
        (vec!["--search", "door"], Some(json!("door"))),
        (
            vec!["--search", "door", "--search", "\"a b\""],
            Some(json!("door \"a b\"")),
        ),
    ] {
        let mut command = project.piq(&["docs", "--select", "params.id"]);
        assert!(command.args(&flags).output().unwrap().status.success());
        let request: serde_json::Value =
            serde_json::from_slice(&fs::read(project.path("query.json")).unwrap()).unwrap();
        assert_eq!(request["query"].get("search"), expected.as_ref());
        // The key for unique fields is also missing from a query without them
        assert_eq!(request["query"].get("limitBy"), None);
    }
}

#[test]
fn a_generator_receives_the_unique_fields() {
    let project = Project::new(
        r#"if [ -n "$PIQ_QUERY" ]; then
             printf %s "$PIQ_QUERY" > query.json
             echo '{"rows":[{"params":{"id":"a"}},{"params":{"id":"b"}}]}'
           else
             echo '{"version":1,"collections":{"docs":{"host":"it is in a database"}}}'
           fi > "$PIQ_OUTPUT""#,
    );
    let output = project
        .piq(&["docs", "--select", "params.id", "--raw", "--offset", "1"])
        .args(["--limit", "2", "--sort", "params.id"])
        .args(["--limit-by", "params.id,params.n:2"])
        .output()
        .unwrap();
    assert_eq!(text(&output.stdout), "b\n");
    let request: serde_json::Value =
        serde_json::from_slice(&fs::read(project.path("query.json")).unwrap()).unwrap();
    assert_eq!(
        request["query"]["limitBy"],
        json!({"fields":["params.id","params.n"],"limit":2})
    );
    assert_eq!(request["query"]["limit"], 3);
}

/// An older `piqit` ignores an offset, so piq applies it to the answer.
#[test]
fn a_generator_does_not_receive_the_offset() {
    let project = Project::new(
        r#"if [ -n "$PIQ_QUERY" ]; then
             printf %s "$PIQ_QUERY" > query.json
             echo '{"rows":[{"params":{"id":"a"}},{"params":{"id":"b"}},{"params":{"id":"c"}}]}'
           else
             echo '{"version":1,"collections":{"docs":{"host":"it is in a database"}}}'
           fi > "$PIQ_OUTPUT""#,
    );
    let max = usize::MAX.to_string();
    let cases = [
        (vec!["--offset", "1"], json!(null), "b\nc\n"),
        (vec!["--offset", "1", "--limit", "2"], json!(3), "b\nc\n"),
        (vec!["--offset", "3", "--limit", "2"], json!(5), ""),
        (vec!["--offset", "4"], json!(null), ""),
        (vec!["--offset", "4", "--limit", "0"], json!(0), ""),
        (vec!["--offset", "2", "--limit", &max], json!(null), "c\n"),
        (vec!["--offset", &max, "--limit", "1"], json!(null), ""),
    ];
    for (flags, limit, rows) in cases {
        let output = project
            .piq(&["docs", "--select", "params.id", "--raw"])
            .args(&flags)
            .output()
            .unwrap();
        assert_eq!(
            (text(&output.stdout), text(&output.stderr)),
            (rows.into(), String::new()),
            "{flags:?}"
        );
        let request: serde_json::Value =
            serde_json::from_slice(&fs::read(project.path("query.json")).unwrap()).unwrap();
        assert_eq!(request["query"]["limit"], limit, "{flags:?}");
        assert!(request["query"].get("offset").is_none(), "{flags:?}");
    }
}

#[test]
fn finds_the_nearest_config_and_resolves_paths_from_it() {
    let project = Project::with_manifest("");
    fs::create_dir_all(project.path("src/deep")).unwrap();
    let deep = project.path("src/deep");
    assert_eq!(project.query(|c| c.current_dir(&deep)), 1);

    let elsewhere = tempfile::tempdir().unwrap();
    let config = project.path("piq.json");
    assert_eq!(
        project.query(|c| c.current_dir(elsewhere.path()).arg("--config").arg(&config)),
        2
    );

    let output = project
        .piq(&["docs", "--select", "params.id"])
        .current_dir(elsewhere.path())
        .output()
        .unwrap();
    assert!(text(&output.stderr).contains("No piq config found"));
}

#[test]
fn writes_everything_to_a_slow_reader() {
    let project = Project::with_manifest("");
    for i in 0..2000 {
        fs::write(
            project.path(&format!("docs/{i:04}-{}.md", "x".repeat(40))),
            "",
        )
        .unwrap();
    }
    let mut child = project
        .piq(&["docs", "--select", "file.path", "--raw"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let mut stdout = vec![];
    child
        .stdout
        .take()
        .unwrap()
        .read_to_end(&mut stdout)
        .unwrap();
    assert!(child.wait().unwrap().success());
    assert!(stdout.len() > 64 * 1024);
    assert_eq!(text(&stdout).lines().count(), 2001);
}

#[test]
fn a_reader_that_stops_early_is_not_an_error() {
    let project = Project::with_manifest("");
    for i in 0..2000 {
        fs::write(
            project.path(&format!("docs/{i:04}-{}.md", "x".repeat(40))),
            "",
        )
        .unwrap();
    }
    let mut child = project
        .piq(&["docs", "--select", "file.path", "--raw"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn generator_summarises_before_pagination() {
    let project = Project::new(
        r#"if [ -n "$PIQ_QUERY" ]; then
        printf %s "$PIQ_QUERY" > query.json
        echo '{"rows":[{"key":"a","count":3},{"key":"b","count":2}]}'
    else
        echo '{"version":1,"collections":{"docs":{"host":"database"}}}'
    fi > "$PIQ_OUTPUT""#,
    );
    let output = project
        .piq(&[
            "docs",
            "--group-by",
            "key=params.id",
            "--count",
            "--having",
            "count:gt=1",
            "--offset",
            "1",
            "--limit",
            "1",
        ])
        .output()
        .unwrap();
    assert_eq!(text(&output.stdout), "{\"key\":\"b\",\"count\":2}\n");
    let request: serde_json::Value =
        serde_json::from_slice(&fs::read(project.path("query.json")).unwrap()).unwrap();
    let q = &request["query"];
    assert_eq!(q["limit"], 2);
    assert_eq!(q["groupBy"], json!(["key=params.id"]));
    assert_eq!(q["aggregates"], json!(["count"]));
    assert_eq!(q["having"], json!({"count":{"gt":1.0}}));
}
