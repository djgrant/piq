//! Changes a config's inputs at random, and checks that the command never
//! uses a manifest that is out of date.
//!
//! `PIQ_RANDOM_CASES` sets how much to run, as in `piq-core`.

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::Config;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

/// The names of the documents depend on every input, so that a query shows
/// which state of the inputs the manifest was made from.
const GENERATOR: &str = r#"
state="$(cat schema.txt 2>/dev/null)-$PIQ_TEST_VALUE-$(ls parts | tr -d '\n')"
mkdir -p "docs/$state"
echo > "docs/$state/$state.md"
cat > "$PIQ_OUTPUT" <<END
{
  "version": 1,
  "inputs": [
    { "type": "file", "path": "schema.txt" },
    { "type": "file", "path": "parts" },
    { "type": "env", "name": "PIQ_TEST_VALUE" }
  ],
  "collections": { "docs": { "base": "docs/$state", "path": "{id}.md" } }
}
END
"#;

#[derive(Debug, Clone)]
enum Change {
    Write(&'static str),
    /// Puts an older file in place, as `mv` does
    Replace(&'static str),
    Delete,
    TogglePart(&'static str),
}

#[derive(Debug, Clone)]
enum Step {
    Change(Change),
    /// Makes a change this many milliseconds after a command starts
    ChangeDuringQuery(Change, u64),
    SetVariable(Option<&'static str>),
    /// Waits until the last change is old enough for the manifest to be saved
    Wait,
    /// Runs several commands at once, which share the saved manifest
    Query {
        no_cache: bool,
        commands: usize,
    },
}

fn change() -> impl Strategy<Value = Change> {
    // The same length, so that the size does not reveal a change
    let text = select(&["a", "b", "c"][..]);
    prop_oneof![
        2 => text.clone().prop_map(Change::Write),
        1 => text.clone().prop_map(Change::Replace),
        1 => Just(Change::Delete),
        1 => text.prop_map(Change::TogglePart),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    let value = proptest::option::of(select(&["a", "b"][..]));
    prop_oneof![
        4 => change().prop_map(Step::Change),
        3 => (change(), 0u64..25).prop_map(|(change, ms)| Step::ChangeDuringQuery(change, ms)),
        1 => value.prop_map(Step::SetVariable),
        3 => Just(Step::Wait),
        6 => (prop::bool::weighted(0.1), select(&[1, 1, 1, 4][..]))
            .prop_map(|(no_cache, commands)| Step::Query { no_cache, commands }),
    ]
}

/// `count` is different for each change.
fn apply(change: &Change, dir: &Path, count: usize) {
    let schema = dir.join("schema.txt");
    match change {
        Change::Write(text) => fs::write(schema, text).unwrap(),
        Change::Replace(text) => {
            let other = dir.join("other.txt");
            fs::write(&other, text).unwrap();
            // Files with the same size and time cannot be told apart
            let age = Duration::from_secs(60 + count as u64);
            let file = fs::File::options().write(true).open(&other).unwrap();
            file.set_modified(SystemTime::now() - age).unwrap();
            fs::rename(&other, schema).unwrap();
        }
        Change::Delete => drop(fs::remove_file(schema)),
        Change::TogglePart(name) => {
            let part = dir.join("parts").join(name);
            if fs::remove_file(&part).is_err() {
                fs::write(&part, "").unwrap();
            }
        }
    }
}

fn piq(dir: &Path, variable: Option<&str>) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_piq"));
    command
        .args(["docs", "--select", "params.id", "--raw"])
        .current_dir(dir)
        .env("PIQ_CACHE_DIR", dir.join("cache"))
        .env_remove("PIQ_TEST_VALUE")
        .envs(variable.map(|value| ("PIQ_TEST_VALUE", value)));
    command
}

fn output(command: &mut Command) -> String {
    let output = command.output().unwrap();
    let text = [output.stdout, output.stderr].concat();
    String::from_utf8(text).unwrap().trim_end().to_owned()
}

fn cases() -> u32 {
    let cases = std::env::var("PIQ_RANDOM_CASES").map_or(300, |n| n.parse().unwrap());
    // Each case starts many processes. They start slowly on Windows, where
    // thousands of cases would take longer than CI allows
    let most = if cfg!(windows) { 200 } else { u32::MAX };
    (cases / 10).clamp(1, most)
}

proptest! {
    #![proptest_config(Config {
        cases: cases(),
        failure_persistence: None,
        max_shrink_iters: 200,
        ..Config::default()
    })]

    #[test]
    fn never_uses_a_manifest_that_is_out_of_date(steps in vec(step(), 5..30)) {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        fs::create_dir(dir.join("parts")).unwrap();
        fs::write(dir.join("generate.sh"), GENERATOR).unwrap();
        fs::write(
            dir.join("piq.json"),
            r#"{"generator":{"command":["sh","generate.sh"]}}"#,
        )
        .unwrap();

        let mut variable = None;
        for (count, step) in steps.iter().enumerate() {
            match step {
                Step::Change(change) => apply(change, dir, count),
                Step::ChangeDuringQuery(change, ms) => {
                    // This command may use the old or the new state. Later
                    // ones must use the new state
                    let mut command = piq(dir, variable);
                    let mut child = command
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .unwrap();
                    std::thread::sleep(Duration::from_millis(*ms));
                    apply(change, dir, count);
                    child.wait().unwrap();
                }
                Step::SetVariable(value) => variable = *value,
                Step::Wait => std::thread::sleep(Duration::from_millis(25)),
                Step::Query { no_cache, commands } => {
                    let text = fs::read_to_string(dir.join("schema.txt")).unwrap_or_default();
                    let mut parts: Vec<_> = fs::read_dir(dir.join("parts"))
                        .unwrap()
                        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                        .collect();
                    parts.sort();
                    let expected = format!("{text}-{}-{}", variable.unwrap_or(""), parts.concat());
                    let outputs: Vec<String> = std::thread::scope(|scope| {
                        let run = || {
                            let mut command = piq(dir, variable);
                            output(command.args(no_cache.then_some("--no-cache")))
                        };
                        let running: Vec<_> = (0..*commands).map(|_| scope.spawn(run)).collect();
                        running.into_iter().map(|c| c.join().unwrap()).collect()
                    });
                    for output in outputs {
                        prop_assert_eq!(&output, &expected);
                    }
                }
            }
        }
    }
}
