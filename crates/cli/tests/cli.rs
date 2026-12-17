//! Integration tests for the `tier-drop` binary over temporary ledger directories.
//!
//! The walkthrough test reads the `## Walkthrough` block of the repository README and runs it
//! line by line, so the README and the test cannot drift apart.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

const README: &str = include_str!("../../../README.md");
const BIN: &str = env!("CARGO_BIN_EXE_tier-drop");

/// A unique temporary directory removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        static N: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "tier-drop-cli-{name}-{}-{nanos}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Run the binary in `dir` with `args`, optionally feeding `stdin_file` (relative to `dir`).
fn run(dir: &Path, args: &[&str], stdin_file: Option<&str>) -> Output {
    let stdin = match stdin_file {
        Some(f) => Stdio::from(std::fs::File::open(dir.join(f)).unwrap()),
        None => Stdio::null(),
    };
    Command::new(BIN)
        .args(args)
        .current_dir(dir)
        .stdin(stdin)
        .output()
        .unwrap()
}

fn stdout_json(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}",
            String::from_utf8_lossy(&o.stdout)
        )
    })
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap_or(-1)
}

fn lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect()
}

/// One step of the README walkthrough.
enum Step {
    /// `cat > FILE <<'EOF'` … `EOF`.
    Write { file: String, body: String },
    /// `tier-drop ARGS [< IN] [> OUT]  # exits N`.
    Run {
        line: String,
        args: Vec<String>,
        stdin: Option<String>,
        stdout: Option<String>,
        expect: i32,
    },
}

/// The shell block under `## Walkthrough`, parsed into steps.
fn walkthrough_steps() -> Vec<Step> {
    let section = README
        .split("\n## Walkthrough\n")
        .nth(1)
        .expect("README has a ## Walkthrough section");
    let block = section
        .split("```sh\n")
        .nth(1)
        .and_then(|b| b.split("\n```").next())
        .expect("the Walkthrough section has a ```sh block");
    let mut steps = Vec::new();
    let mut it = block.lines();
    while let Some(line) = it.next() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("cat > ") {
            let file = rest
                .strip_suffix(" <<'EOF'")
                .expect("heredoc form `cat > FILE <<'EOF'`")
                .to_string();
            let mut body = String::new();
            for l in it.by_ref() {
                if l == "EOF" {
                    break;
                }
                body.push_str(l);
                body.push('\n');
            }
            steps.push(Step::Write { file, body });
            continue;
        }
        let (command, comment) = match trimmed.split_once("  # ") {
            Some((c, m)) => (c.trim(), Some(m)),
            None => (trimmed, None),
        };
        let expect = comment
            .and_then(|m| m.strip_prefix("exits "))
            .and_then(|m| m.chars().next())
            .and_then(|c| c.to_digit(10))
            .map_or(0, |d| d as i32);
        let mut words = command.split_whitespace();
        assert_eq!(words.next(), Some("tier-drop"), "unsupported line: {line}");
        let (mut args, mut stdin, mut stdout) = (Vec::new(), None, None);
        while let Some(w) = words.next() {
            match w {
                "<" => stdin = words.next().map(str::to_string),
                ">" => stdout = words.next().map(str::to_string),
                _ => args.push(w.to_string()),
            }
        }
        steps.push(Step::Run {
            line: command.to_string(),
            args,
            stdin,
            stdout,
            expect,
        });
    }
    steps
}

/// Run the README walkthrough in `dir`; returns each command line with its output.
fn run_walkthrough(dir: &Path) -> Vec<(String, Output)> {
    let mut outputs = Vec::new();
    for step in walkthrough_steps() {
        match step {
            Step::Write { file, body } => std::fs::write(dir.join(file), body).unwrap(),
            Step::Run {
                line,
                args,
                stdin,
                stdout,
                expect,
            } => {
                let argv: Vec<&str> = args.iter().map(String::as_str).collect();
                let o = run(dir, &argv, stdin.as_deref());
                assert_eq!(
                    code(&o),
                    expect,
                    "`{line}` exited {}; stdout {} stderr {}",
                    code(&o),
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                );
                if let Some(f) = stdout {
                    std::fs::write(dir.join(f), &o.stdout).unwrap();
                }
                outputs.push((line, o));
            }
        }
    }
    outputs
}

/// Only the file-writing steps of the walkthrough plus the registry: a task, two attempts.
fn setup_files(dir: &Path) {
    let o = run(dir, &["registry", "example"], None);
    assert_eq!(code(&o), 0);
    std::fs::write(dir.join("registry.json"), &o.stdout).unwrap();
    for step in walkthrough_steps() {
        if let Step::Write { file, body } = step {
            std::fs::write(dir.join(file), body).unwrap();
        }
    }
}

fn output_of<'a>(outputs: &'a [(String, Output)], prefix: &str) -> &'a Output {
    &outputs
        .iter()
        .rev()
        .find(|(l, _)| l.starts_with(prefix))
        .unwrap_or_else(|| panic!("no step starting with `{prefix}`"))
        .1
}

const RECORD: [&str; 8] = [
    "attempt",
    "record",
    "--ledger",
    "ledger",
    "--task",
    "task.json",
    "--registry",
    "registry.json",
];

#[test]
fn walkthrough_from_readme_runs_end_to_end() {
    let tmp = TempDir::new("walkthrough");
    let dir = tmp.path();
    let outputs = run_walkthrough(dir);

    let plan = stdout_json(output_of(&outputs, "tier-drop plan"));
    assert_eq!(plan["kind"], "try");
    assert_eq!(plan["tier"], "system_one");
    assert!(!plan["candidates"].as_array().unwrap().is_empty());

    let decision = stdout_json(output_of(&outputs, "tier-drop decide"));
    assert!(!decision["winner"].is_null(), "winner is null: {decision}");
    assert_eq!(decision["winner"]["candidate"]["model_id"], "jev");

    // The task was appended once although two attempt records and decide each saw it.
    assert_eq!(lines(&dir.join("ledger/tasks.jsonl")).len(), 1);
    assert_eq!(lines(&dir.join("ledger/attempts.jsonl")).len(), 2);
    let decisions = lines(&dir.join("ledger/decisions.jsonl"));
    assert_eq!(decisions.len(), 1);
    let stored: Value = serde_json::from_str(&decisions[0]).unwrap();
    assert!(!stored["winner"].is_null());
    assert_eq!(stored["schema_version"], "tier-drop.routing_decision/3");
    assert_eq!(stored["record_sha256"].as_str().unwrap().len(), 64);

    let verify = stdout_json(output_of(&outputs, "tier-drop ledger verify"));
    assert_eq!(verify["ok"], true);

    // The abstention was accepted and is a dataset row for processing.
    let abstained = output_of(&outputs, "tier-drop attempt record --ledger ledger --task task.json --registry registry.json < attempt-2.json");
    let fr = stdout_json(abstained);
    assert_eq!(fr["floor_result"]["passed"], false);
    let process = run(
        dir,
        &[
            "dataset",
            "export",
            "--ledger",
            "ledger",
            "--purpose",
            "process",
        ],
        None,
    );
    assert_eq!(code(&process), 0);
    let rows: Vec<Value> = String::from_utf8_lossy(&process.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|r| r["outcome"] == "abstained"));
    // Generated ids are 26-character ULIDs.
    assert!(rows
        .iter()
        .all(|r| r["attempt_id"].as_str().unwrap().len() == 26));
}

#[test]
fn ledger_verify_names_the_tampered_attempt_line() {
    let tmp = TempDir::new("tamper");
    let dir = tmp.path();
    run_walkthrough(dir);
    let path = dir.join("ledger/attempts.jsonl");
    let mut bytes = std::fs::read(&path).unwrap();
    // Change one digit of the second line's latency (55 -> 65).
    let second_start = bytes.iter().position(|b| *b == b'\n').unwrap() + 1;
    let needle = b"\"latency_ms\":55";
    let at = bytes[second_start..]
        .windows(needle.len())
        .position(|w| w == needle)
        .unwrap()
        + second_start
        + needle.len()
        - 2;
    bytes[at] = b'6';
    std::fs::write(&path, bytes).unwrap();

    let o = run(dir, &["ledger", "verify", "--ledger", "ledger"], None);
    assert_eq!(code(&o), 1);
    let report = stdout_json(&o);
    assert_eq!(report["ok"], false);
    let ms = report["mismatches"].as_array().unwrap();
    assert_eq!(ms.len(), 1);
    assert_eq!(ms[0]["location"], "attempts.jsonl:2");
    assert!(String::from_utf8_lossy(&o.stderr).contains("attempts.jsonl:2"));
}

#[test]
fn schemas_lists_fourteen_and_names_routing_decision() {
    let tmp = TempDir::new("schemas");
    let dir = tmp.path();
    let one = run(dir, &["schemas", "routing_decision"], None);
    assert_eq!(code(&one), 0);
    assert_eq!(stdout_json(&one)["title"], "RoutingDecision");
    let adjacent = run(dir, &["schemas", "adjacent_moves"], None);
    assert_eq!(code(&adjacent), 0);
    assert_eq!(stdout_json(&adjacent)["title"], "AdjacentMoves");
    let all = run(dir, &["schemas"], None);
    assert_eq!(code(&all), 0);
    let keys: Vec<String> = stdout_json(&all)
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert_eq!(
        keys,
        vec![
            "adjacent_moves",
            "attempt",
            "disqualification",
            "eval_item",
            "eval_run",
            "eval_split",
            "plan",
            "policy",
            "registry",
            "route",
            "route_inputs",
            "route_record",
            "routing_decision",
            "task"
        ]
    );
    assert_eq!(keys.len(), 14);
    assert_eq!(code(&run(dir, &["schemas", "nope"], None)), 2);
}

#[test]
fn adjacent_lists_moves_over_the_example_registry() {
    let tmp = TempDir::new("adjacent");
    let dir = tmp.path();
    setup_files(dir);
    std::fs::write(
        dir.join("from.json"),
        r#"{ "model_id": "jev", "reasoning_level": "none" }"#,
    )
    .unwrap();
    let o = run(
        dir,
        &[
            "adjacent",
            "--from",
            "from.json",
            "--task",
            "task.json",
            "--registry",
            "registry.json",
            "--ledger",
            "ledger",
        ],
        None,
    );
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let a = stdout_json(&o);
    assert_eq!(a["schema_version"], "tier-drop.adjacent_moves/1");
    assert_eq!(a["task_id"], "ticket-4711");
    assert_eq!(a["family"], "ticket.priority");
    assert_eq!(a["from"]["tier"], "system_one");
    assert_eq!(
        a["ladder"],
        serde_json::json!(["system_one", "cheap_generalist"])
    );
    assert_eq!(a["issues"], serde_json::json!([]));
    let moves = a["moves"].as_array().unwrap();
    assert_eq!(moves.len(), 3);
    // another lineage at the same tier comes before the tier above
    assert_eq!(moves[0]["kind"], "same_tier_other_lineage");
    assert_eq!(moves[0]["to"]["model_id"], "laya");
    assert_eq!(moves[1]["kind"], "one_tier_up");
    assert_eq!(moves[1]["to"]["model_id"], "qwen-3.8-27b");
    assert_eq!(moves[1]["to"]["reasoning_level"], "none");
    assert_eq!(
        moves[1]["passed_over"],
        serde_json::json!([{ "tier": "specialised", "reason": "no_fitting_candidates" }])
    );
    assert_eq!(moves[2]["to"]["reasoning_level"], "thinking");
    // the walkthrough task forbids remote calls, so no remote model is a target
    for m in moves {
        assert_ne!(m["to"]["model_id"], "deepseek-4.1-flash");
        assert_ne!(m["to"]["model_id"], "opus-5.5");
    }

    // an unknown model is a validation failure: exit 1 with the issue described
    std::fs::write(
        dir.join("from-unknown.json"),
        r#"{ "model_id": "nope", "reasoning_level": "none" }"#,
    )
    .unwrap();
    let bad = run(
        dir,
        &[
            "adjacent",
            "--from",
            "from-unknown.json",
            "--task",
            "task.json",
            "--registry",
            "registry.json",
        ],
        None,
    );
    assert_eq!(code(&bad), 1);
    let b = stdout_json(&bad);
    assert_eq!(b["issues"][0]["code"], "unknown_model");
    assert_eq!(b["moves"], serde_json::json!([]));
}

#[test]
fn registry_validate_accepts_the_example_with_its_lineages() {
    let tmp = TempDir::new("registry-lineage");
    let dir = tmp.path();
    let o = run(dir, &["registry", "example"], None);
    assert_eq!(code(&o), 0);
    std::fs::write(dir.join("registry.json"), &o.stdout).unwrap();
    let v = run(dir, &["registry", "validate", "registry.json"], None);
    assert_eq!(code(&v), 0, "{}", String::from_utf8_lossy(&v.stdout));
    assert_eq!(stdout_json(&v)["valid"], true);
    let registry = stdout_json(&o);
    for m in registry["models"].as_array().unwrap() {
        assert!(
            m["lineage"].as_str().is_some_and(|l| !l.is_empty()),
            "model {} has no lineage",
            m["id"]
        );
    }
}

#[test]
fn exit_codes_ok_validation_and_usage() {
    let tmp = TempDir::new("exit");
    let dir = tmp.path();
    setup_files(dir);
    assert_eq!(
        code(&run(dir, &["registry", "validate", "registry.json"], None)),
        0
    );

    // An attempt recorded before the task was created: exit 1, issues, nothing written.
    let a: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("attempt-1.json")).unwrap())
            .unwrap();
    let mut early = a.clone();
    early["recorded_at"] = Value::String("2026-10-19T08:59:59Z".into());
    std::fs::write(dir.join("early.json"), early.to_string()).unwrap();
    let o = run(dir, &RECORD, Some("early.json"));
    assert_eq!(code(&o), 1);
    let out = stdout_json(&o);
    assert_eq!(out["ok"], false);
    assert!(out["issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["code"] == "recorded_before_task_created"));
    assert!(!dir.join("ledger/attempts.jsonl").exists());
    assert!(!dir.join("ledger/tasks.jsonl").exists());

    // A passing attempt: exit 0. Recording the same attempt id again: exit 1.
    let mut ok = a.clone();
    ok["attempt_id"] = Value::String("a-1".into());
    std::fs::write(dir.join("ok.json"), ok.to_string()).unwrap();
    assert_eq!(code(&run(dir, &RECORD, Some("ok.json"))), 0);
    let dup = run(dir, &RECORD, Some("ok.json"));
    assert_eq!(code(&dup), 1);
    assert!(stdout_json(&dup)["issues"][0]["code"] == "duplicate_attempt_id");

    // Usage errors: exit 2.
    assert_eq!(
        code(&run(dir, &["plan", "--bogus", "--task", "task.json"], None)),
        2
    );
    assert_eq!(code(&run(dir, &["plan"], None)), 2);
    assert_eq!(
        code(&run(
            dir,
            &[
                "dataset",
                "export",
                "--ledger",
                "ledger",
                "--purpose",
                "sell"
            ],
            None
        )),
        2
    );
}

#[test]
fn dataset_export_train_omits_attempt_without_train_right() {
    let tmp = TempDir::new("dataset");
    let dir = tmp.path();
    setup_files(dir);
    let a: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("attempt-1.json")).unwrap())
            .unwrap();
    let mut no_train = a.clone();
    no_train["attempt_id"] = Value::String("a-no-train".into());
    no_train["rights"]["train"] = Value::Bool(false);
    let mut yes_train = a;
    yes_train["attempt_id"] = Value::String("a-train".into());
    yes_train["candidate"]["model_id"] = Value::String("laya".into());
    std::fs::write(dir.join("no-train.json"), no_train.to_string()).unwrap();
    std::fs::write(dir.join("train.json"), yes_train.to_string()).unwrap();
    assert_eq!(code(&run(dir, &RECORD, Some("no-train.json"))), 0);
    assert_eq!(code(&run(dir, &RECORD, Some("train.json"))), 0);

    let ids = |purpose: &str| -> Vec<String> {
        let o = run(
            dir,
            &[
                "dataset",
                "export",
                "--ledger",
                "ledger",
                "--purpose",
                purpose,
            ],
            None,
        );
        assert_eq!(code(&o), 0);
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(|l| {
                serde_json::from_str::<Value>(l).unwrap()["attempt_id"]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect()
    };
    assert_eq!(ids("train"), vec!["a-train"]);
    assert_eq!(ids("process"), vec!["a-no-train", "a-train"]);
}

#[test]
fn expired_disqualification_does_not_block_plan_and_future_one_does() {
    let disqualify = |dir: &Path, expires: &str| {
        let o = run(
            dir,
            &[
                "disqualify",
                "--ledger",
                "ledger",
                "--registry",
                "registry.json",
                "--family",
                "ticket.priority",
                "--tier",
                "system_one",
                "--reason",
                "operator",
                "--evidence",
                "a-1,a-0",
                "--detail",
                "operator review",
                "--expires-at",
                expires,
            ],
            None,
        );
        assert_eq!(
            code(&o),
            0,
            "disqualify failed: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        stdout_json(&o)
    };
    let plan = |dir: &Path| {
        let o = run(
            dir,
            &[
                "plan",
                "--task",
                "task.json",
                "--registry",
                "registry.json",
                "--ledger",
                "ledger",
            ],
            None,
        );
        assert_eq!(code(&o), 0);
        stdout_json(&o)
    };

    let expired = TempDir::new("dq-expired");
    setup_files(expired.path());
    let record = disqualify(expired.path(), "2000-01-01T00:00:00Z");
    assert_eq!(record["evidence"], serde_json::json!(["a-0", "a-1"]));
    assert_eq!(record["registry_as_of"], "2026-10-19");
    assert!(record["disqualification_id"]
        .as_str()
        .unwrap()
        .starts_with("dq-"));
    assert_eq!(plan(expired.path())["tier"], "system_one");

    let future = TempDir::new("dq-future");
    setup_files(future.path());
    let record = disqualify(future.path(), "2999-01-01T00:00:00Z");
    let p = plan(future.path());
    assert_ne!(p["tier"], "system_one");
    let skipped = p["skipped"].as_array().unwrap();
    assert!(skipped.iter().any(|s| s["tier"] == "system_one"
        && s["reason"] == "disqualified"
        && s["detail"]
            .as_str()
            .unwrap()
            .contains(record["disqualification_id"].as_str().unwrap())));

    // A malformed expiry is a usage error.
    let o = run(
        future.path(),
        &[
            "disqualify",
            "--ledger",
            "ledger",
            "--registry",
            "registry.json",
            "--family",
            "f",
            "--tier",
            "frontier",
            "--reason",
            "operator",
            "--evidence",
            "x",
            "--detail",
            "d",
            "--expires-at",
            "tomorrow",
        ],
        None,
    );
    assert_eq!(code(&o), 2);
}

#[test]
fn eval_split_and_summarise_append_sealed_records() {
    let tmp = TempDir::new("eval");
    let dir = tmp.path();
    run_walkthrough(dir);
    let items = serde_json::json!([
        { "item_id": "i1", "family": "ticket.priority", "source_family": "helpdesk-a",
          "input_sha256": "00", "expected_sha256": null, "oracle": "exact" },
        { "item_id": "i2", "family": "ticket.priority", "source_family": "helpdesk-b",
          "input_sha256": "01", "expected_sha256": null, "oracle": "exact" }
    ]);
    std::fs::write(dir.join("items.json"), items.to_string()).unwrap();
    let split = run(
        dir,
        &[
            "eval",
            "split",
            "--items",
            "items.json",
            "--ledger",
            "ledger",
        ],
        None,
    );
    assert_eq!(code(&split), 0);
    assert_eq!(stdout_json(&split)["items"].as_array().unwrap().len(), 2);
    assert_eq!(lines(&dir.join("ledger/eval-splits.jsonl")).len(), 1);

    std::fs::write(
        dir.join("candidate.json"),
        r#"{ "kind": "single", "model_id": "jev", "reasoning_level": "none" }"#,
    )
    .unwrap();
    let run_out = run(
        dir,
        &[
            "eval",
            "summarise",
            "--ledger",
            "ledger",
            "--family",
            "ticket.priority",
            "--tier",
            "system_one",
            "--candidate",
            "candidate.json",
            "--task",
            "task.json",
        ],
        None,
    );
    assert_eq!(code(&run_out), 0);
    let er = stdout_json(&run_out);
    assert_eq!(er["n"], 1);
    assert_eq!(er["pass_rate"], 1.0);
    assert_eq!(lines(&dir.join("ledger/eval-runs.jsonl")).len(), 1);

    let show = run(
        dir,
        &[
            "ledger",
            "show",
            "--ledger",
            "ledger",
            "--kind",
            "eval-runs",
            "--family",
            "ticket.priority",
        ],
        None,
    );
    assert_eq!(code(&show), 0);
    let shown = stdout_json(&show);
    assert_eq!(shown["eval-runs"].as_array().unwrap().len(), 1);
    assert!(shown.get("attempts").is_none());
    assert_eq!(
        code(&run(dir, &["ledger", "verify", "--ledger", "ledger"], None)),
        0
    );
}

fn record_failing_on_items(dir: &Path, ledger: &str) -> Vec<Value> {
    (0..5)
        .map(|i| {
            let attempt = serde_json::json!({
                "attempt_id": format!("held-{i}"), "task_id": "ticket-4711", "family": "ticket.priority",
                "tier": "system_one",
                "candidate": { "kind": "single", "model_id": "jev", "reasoning_level": "none" },
                "outcome": "answered", "metrics": { "quality": 0.1, "accuracy": 0.1, "completeness": 0.1 },
                "judge": { "kind": "model", "ref": "a-judge" }, "cost_usd": 0.0, "latency_ms": 40,
                "tokens": { "input": 10, "output": 1 },
                "input_sha256": "6708cfa2dde6152d5035c74ab58c9e623324ec1abf2435431c2e4296a945e4ef",
                "output_sha256": null,
                "rights": { "process": true, "train": true, "send_remote": false, "export": true },
                "eval_item_id": format!("i-{i}"),
                "recorded_at": format!("2026-10-19T10:0{i}:00Z")
            });
            let file = format!("held-{i}.json");
            std::fs::write(dir.join(&file), attempt.to_string()).unwrap();
            let o = run(
                dir,
                &[
                    "attempt",
                    "record",
                    "--ledger",
                    ledger,
                    "--task",
                    "task.json",
                    "--registry",
                    "registry.json",
                    "--policy",
                    "policy.json",
                ],
                Some(&file),
            );
            assert_eq!(code(&o), 1, "{}", String::from_utf8_lossy(&o.stderr));
            stdout_json(&o)["disqualification"].clone()
        })
        .collect()
}

fn split_into(dir: &Path, ledger: &str, fraction: f64) {
    let items: Vec<Value> = (0..5)
        .map(|i| {
            serde_json::json!({ "item_id": format!("i-{i}"), "family": "ticket.priority",
                "source_family": format!("source-{i}"), "input_sha256": "00",
                "expected_sha256": null, "oracle": "exact" })
        })
        .collect();
    std::fs::write(dir.join("items.json"), Value::Array(items).to_string()).unwrap();
    let mut policy: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("policy.json")).unwrap()).unwrap();
    policy["holdout"]["fraction"] = serde_json::json!(fraction);
    std::fs::write(dir.join("split-policy.json"), policy.to_string()).unwrap();
    let o = run(
        dir,
        &[
            "eval",
            "split",
            "--items",
            "items.json",
            "--policy",
            "split-policy.json",
            "--ledger",
            ledger,
        ],
        None,
    );
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
}

#[test]
fn attempt_record_assesses_disqualification_on_the_ledgers_held_out_items_only() {
    let tmp = TempDir::new("held-out");
    let dir = tmp.path();
    setup_files(dir);
    let o = run(dir, &["policy", "default"], None);
    let mut policy = stdout_json(&o);
    assert_eq!(policy["schema_version"], "tier-drop.policy/5");
    policy["disqualify"]["require_full_coverage"] = serde_json::json!(false);
    std::fs::write(dir.join("policy.json"), policy.to_string()).unwrap();

    let unsplit = record_failing_on_items(dir, "ledger-unsplit");
    assert!(unsplit.iter().all(Value::is_null), "{unsplit:?}");
    assert!(lines(&dir.join("ledger-unsplit/disqualifications.jsonl")).is_empty());

    split_into(dir, "ledger-train", 0.0);
    let train = record_failing_on_items(dir, "ledger-train");
    assert!(train.iter().all(Value::is_null), "{train:?}");

    split_into(dir, "ledger-held", 1.01);
    let held = record_failing_on_items(dir, "ledger-held");
    assert!(held[..4].iter().all(Value::is_null), "{held:?}");
    let d = &held[4];
    assert_eq!(d["reason"], "floors_not_met");
    assert_eq!(d["schema_version"], "tier-drop.disqualification/2");
    assert_eq!(d["held_out"]["n"], 5);
    assert_eq!(d["held_out"]["passes"], 0);
    assert_eq!(d["held_out"]["confidence"], 0.95);
    assert_eq!(d["held_out"]["judge_kinds"]["model"], 5);
    assert_eq!(
        lines(&dir.join("ledger-held/disqualifications.jsonl")).len(),
        1
    );
    let verify = run(dir, &["ledger", "verify", "--ledger", "ledger-held"], None);
    assert_eq!(code(&verify), 0);
}

fn legacy_attempt_line(dir: &Path, id: &str, model: &str, cost_usd: f64) -> String {
    let mut v: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("attempt-1.json")).unwrap())
            .unwrap();
    v["attempt_id"] = Value::String(id.into());
    v["candidate"]["model_id"] = Value::String(model.into());
    v["cost_usd"] = serde_json::json!(cost_usd);
    v["schema_version"] = Value::String("tier-drop.attempt/1".into());
    v["recorded_at"] = Value::String("2026-10-19T10:00:00Z".into());
    let hash = tier_drop_core::record_sha256(&v);
    v["record_sha256"] = Value::String(hash);
    format!("{}\n", tier_drop_core::canonical_json(&v))
}

#[test]
fn money_legacy_ledger_lines_stay_byte_for_byte_and_new_attempts_are_micro_usd() {
    let tmp = TempDir::new("money");
    let dir = tmp.path();
    setup_files(dir);
    let legacy = legacy_attempt_line(dir, "a-legacy-local", "jev", 0.0)
        + &legacy_attempt_line(dir, "b-legacy-priced", "laya", 0.25);
    std::fs::create_dir_all(dir.join("ledger")).unwrap();
    std::fs::write(dir.join("ledger/attempts.jsonl"), &legacy).unwrap();

    let mut new: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("attempt-1.json")).unwrap())
            .unwrap();
    new.as_object_mut().unwrap().remove("cost_usd");
    new["attempt_id"] = Value::String("c-new-local".into());
    new["schema_version"] = Value::String("tier-drop.attempt/2".into());
    new["cost_micro_usd"] = Value::Null;
    new["cost_basis"] = serde_json::json!({ "kind": "wall_time", "wall_time_ms": 42 });
    std::fs::write(dir.join("new.json"), new.to_string()).unwrap();
    let o = run(dir, &RECORD, Some("new.json"));
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stdout));

    let mut from_readme_shape = new.clone();
    from_readme_shape["attempt_id"] = Value::String("d-readme-shape".into());
    from_readme_shape
        .as_object_mut()
        .unwrap()
        .remove("schema_version");
    from_readme_shape
        .as_object_mut()
        .unwrap()
        .remove("cost_micro_usd");
    from_readme_shape
        .as_object_mut()
        .unwrap()
        .remove("cost_basis");
    from_readme_shape["cost_usd"] = serde_json::json!(0.0);
    std::fs::write(dir.join("readme.json"), from_readme_shape.to_string()).unwrap();
    let o = run(dir, &RECORD, Some("readme.json"));
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stdout));

    let stored = lines(&dir.join("ledger/attempts.jsonl"));
    assert_eq!(stored.len(), 4);
    assert_eq!(format!("{}\n{}\n", stored[0], stored[1]), legacy);
    let written: Value = serde_json::from_str(&stored[3]).unwrap();
    assert_eq!(written["schema_version"], "tier-drop.attempt/2");
    assert!(written["cost_micro_usd"].is_null());
    assert!(written.get("cost_usd").is_none());
    let basis: Value = serde_json::from_str(&stored[2]).unwrap();
    assert_eq!(
        basis["cost_basis"],
        serde_json::json!({ "kind": "wall_time", "wall_time_ms": 42 })
    );

    let mut bad = new.clone();
    bad["attempt_id"] = Value::String("e-bad".into());
    bad.as_object_mut().unwrap().remove("cost_micro_usd");
    std::fs::write(dir.join("bad.json"), bad.to_string()).unwrap();
    let o = run(dir, &RECORD, Some("bad.json"));
    assert_eq!(code(&o), 1);
    assert_eq!(stdout_json(&o)["error"]["code"], "invalid_attempt");
    let mut tariff = new.clone();
    tariff["attempt_id"] = Value::String("f-tariff".into());
    tariff["cost_basis"] = serde_json::json!({ "kind": "tariff" });
    std::fs::write(dir.join("tariff.json"), tariff.to_string()).unwrap();
    let o = run(dir, &RECORD, Some("tariff.json"));
    assert_eq!(code(&o), 1);
    assert!(String::from_utf8_lossy(&o.stdout).contains("tariff_basis_without_cost"));
    assert_eq!(lines(&dir.join("ledger/attempts.jsonl")).len(), 4);

    let decision = stdout_json(&run(
        dir,
        &[
            "decide",
            "--task",
            "task.json",
            "--registry",
            "registry.json",
            "--ledger",
            "ledger",
        ],
        None,
    ));
    assert_eq!(decision["schema_version"], "tier-drop.routing_decision/3");
    let ranked: Vec<&str> = decision["ranking"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["attempt_id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ranked,
        vec![
            "b-legacy-priced",
            "a-legacy-local",
            "c-new-local",
            "d-readme-shape"
        ]
    );
    assert_eq!(decision["ranking"][0]["cost_micro_usd"], 250_000);
    assert_eq!(decision["winner"]["attempt_id"], "b-legacy-priced");
    assert_eq!(
        decision["unpriced"],
        serde_json::json!(["a-legacy-local", "c-new-local", "d-readme-shape"])
    );

    let exported = run(
        dir,
        &[
            "dataset",
            "export",
            "--ledger",
            "ledger",
            "--purpose",
            "train",
        ],
        None,
    );
    assert_eq!(code(&exported), 0);
    let exported = String::from_utf8_lossy(&exported.stdout).to_string();
    assert!(exported.starts_with(&legacy));
    assert_eq!(exported.lines().count(), 4);

    let verify = stdout_json(&run(dir, &["ledger", "verify", "--ledger", "ledger"], None));
    assert_eq!(verify["ok"], true);
}

const PRODUCED_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/disqualification-v2-produced.json"
);
const PRODUCED_FAMILY: &str = "code.fix";
const PRODUCED_ID_PREFIX: &str = "code.fix";
const PRODUCED_LAUNCHER_SLICE: &str = "s31";
const PRODUCED_TIER: &str = "cheap_generalist";
const PRODUCED_HELD_OUT_SOURCES: [&str; 5] = ["02", "03", "05", "09", "16"];
const PRODUCED_TRAIN_SOURCES: [&str; 11] = [
    "01", "04", "06", "07", "08", "10", "11", "12", "13", "14", "15",
];
const PRODUCED_INPUT_SHA256: &str =
    "6708cfa2dde6152d5035c74ab58c9e623324ec1abf2435431c2e4296a945e4ef";

fn produced_attempt_id(source: &str) -> String {
    format!("{PRODUCED_ID_PREFIX}-att-{source}")
}

fn produced_recording_order() -> Vec<String> {
    let mut order: Vec<String> = PRODUCED_HELD_OUT_SOURCES
        .iter()
        .map(|s| produced_attempt_id(s))
        .collect();
    order.reverse();
    order
}

fn produce_disqualification_v2(dir: &Path) -> (String, Value) {
    let o = run(dir, &["registry", "example"], None);
    assert_eq!(code(&o), 0);
    std::fs::write(dir.join("registry.json"), &o.stdout).unwrap();
    let task = serde_json::json!({
        "task_id": "code-fix-0001", "family": PRODUCED_FAMILY, "shape": "code",
        "input_sha256": PRODUCED_INPUT_SHA256,
        "rights": { "process": true, "train": true, "send_remote": false, "export": true },
        "floors": [
            { "metric": "quality", "min": 0.8 },
            { "metric": "accuracy", "min": 0.9 },
            { "metric": "completeness", "min": 0.9 }
        ],
        "qos": { "availability_min": 0.99, "p95_latency_max_ms": 60000, "error_rate_max": 0.02 },
        "review": "strict", "metadata": {}, "created_at": "2026-10-19T09:00:00Z"
    });
    std::fs::write(dir.join("task.json"), task.to_string()).unwrap();

    let items: Vec<Value> = PRODUCED_HELD_OUT_SOURCES
        .iter()
        .chain(PRODUCED_TRAIN_SOURCES.iter())
        .map(|s| {
            serde_json::json!({ "item_id": format!("{PRODUCED_ID_PREFIX}-item-{s}"),
                "family": PRODUCED_FAMILY, "source_family": format!("{PRODUCED_ID_PREFIX}-source-{s}"),
                "input_sha256": PRODUCED_INPUT_SHA256, "expected_sha256": null, "oracle": "exact" })
        })
        .collect();
    std::fs::write(dir.join("items.json"), Value::Array(items).to_string()).unwrap();
    let split = run(
        dir,
        &[
            "eval",
            "split",
            "--items",
            "items.json",
            "--ledger",
            "ledger",
        ],
        None,
    );
    assert_eq!(
        code(&split),
        0,
        "{}",
        String::from_utf8_lossy(&split.stdout)
    );
    let split = stdout_json(&split);
    let held: Vec<String> = split["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["split"] == "holdout")
        .map(|i| i["item_id"].as_str().unwrap().to_string())
        .collect();
    let expected_held: Vec<String> = PRODUCED_HELD_OUT_SOURCES
        .iter()
        .map(|s| format!("{PRODUCED_ID_PREFIX}-item-{s}"))
        .collect();
    assert_eq!(held, expected_held);

    let levels = ["none", "thinking"];
    let order = produced_recording_order();
    let mut appended = Vec::new();
    for (i, attempt_id) in order.iter().enumerate() {
        let source = attempt_id.rsplit('-').next().unwrap();
        let attempt = serde_json::json!({
            "schema_version": "tier-drop.attempt/2",
            "attempt_id": attempt_id, "task_id": "code-fix-0001", "family": PRODUCED_FAMILY,
            "tier": PRODUCED_TIER,
            "candidate": { "kind": "single", "model_id": "qwen-3.8-27b", "reasoning_level": levels[i % 2] },
            "outcome": "answered",
            "metrics": { "quality": 0.2, "accuracy": 0.1, "completeness": 0.3 },
            "judge": { "kind": "deterministic", "ref": "unit-tests" },
            "cost_micro_usd": null,
            "cost_basis": { "kind": "wall_time", "wall_time_ms": 1200 + i as u64 },
            "latency_ms": 1200 + i as u64,
            "tokens": { "input": 900, "output": 240 },
            "input_sha256": PRODUCED_INPUT_SHA256,
            "output_sha256": null,
            "rights": { "process": true, "train": true, "send_remote": false, "export": true },
            "eval_item_id": format!("{PRODUCED_ID_PREFIX}-item-{source}"),
            "recorded_at": format!("2026-10-19T10:0{i}:00Z")
        });
        let file = format!("{attempt_id}.json");
        std::fs::write(dir.join(&file), attempt.to_string()).unwrap();
        let o = run(dir, &RECORD, Some(&file));
        assert_eq!(code(&o), 1, "{}", String::from_utf8_lossy(&o.stdout));
        let out = stdout_json(&o);
        assert_eq!(out["floor_result"]["passed"], false);
        appended.push(out["disqualification"].clone());
    }
    assert!(appended[..4].iter().all(Value::is_null), "{appended:?}");
    let verify = run(dir, &["ledger", "verify", "--ledger", "ledger"], None);
    assert_eq!(code(&verify), 0);

    let file = std::fs::read_to_string(dir.join("ledger/disqualifications.jsonl")).unwrap();
    assert_eq!(file.lines().count(), 1);
    (file, appended[4].clone())
}

fn write_canonical_json(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(k).unwrap());
                out.push(':');
                write_canonical_json(&map[k], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical_json(v, out);
            }
            out.push(']');
        }
        scalar => out.push_str(&serde_json::to_string(scalar).unwrap()),
    }
}

fn canonical_line(value: &Value) -> String {
    let mut out = String::new();
    write_canonical_json(value, &mut out);
    out.push('\n');
    out
}

fn is_slice_id(s: &str) -> bool {
    s.len() > 1 && s.starts_with('s') && s[1..].bytes().all(|b| b.is_ascii_digit())
}

fn published_disqualification_v2() -> (String, Value) {
    let bytes = std::fs::read_to_string(PRODUCED_FIXTURE)
        .unwrap_or_else(|e| panic!("{PRODUCED_FIXTURE} is not readable: {e}"));
    let record: Value = serde_json::from_str(&bytes).unwrap();
    (bytes, record)
}

#[test]
fn produced_disqualification_v2_equals_the_published_fixture_byte_for_byte() {
    let tmp = TempDir::new("dq-v2-produced");
    let (produced, printed) = produce_disqualification_v2(tmp.path());
    let published = std::fs::read_to_string(PRODUCED_FIXTURE).unwrap_or_else(|e| {
        let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("disqualification-v2-produced.json");
        std::fs::write(&out, &produced).unwrap();
        panic!(
            "{PRODUCED_FIXTURE} is not readable ({e}); the produced line is at {}",
            out.display()
        )
    });
    assert_eq!(produced, published);
    assert_eq!(printed, serde_json::from_str::<Value>(&published).unwrap());
}

#[test]
fn produced_and_published_disqualification_v2_have_the_v2_shape_and_held_out_counts() {
    let tmp = TempDir::new("dq-v2-shape");
    let (produced, _) = produce_disqualification_v2(tmp.path());
    let produced: Value = serde_json::from_str(&produced).unwrap();
    let (_, published) = published_disqualification_v2();
    for d in [&produced, &published] {
        assert_eq!(d["schema_version"], "tier-drop.disqualification/2");
        assert_eq!(d["reason"], "floors_not_met");
        assert_eq!(d["tier"], PRODUCED_TIER);
        let held = d
            .get("held_out")
            .filter(|h| h.is_object())
            .expect("held_out is present");
        let attempts = PRODUCED_HELD_OUT_SOURCES.len() as u64;
        assert_eq!(held["n"].as_u64(), Some(attempts));
        assert_eq!(held["passes"].as_u64(), Some(0));
        let kinds = &held["judge_kinds"];
        let judged: u64 = ["deterministic", "model", "human"]
            .iter()
            .map(|k| kinds[*k].as_u64().unwrap())
            .sum();
        assert_eq!(judged, attempts);
        assert_eq!(kinds["deterministic"].as_u64(), Some(attempts));
        assert_eq!(d["evidence"].as_array().unwrap().len() as u64, attempts);
    }
}

#[test]
fn produced_and_published_disqualification_v2_family_is_an_activity_not_a_slice_id() {
    let tmp = TempDir::new("dq-v2-family");
    let (produced, _) = produce_disqualification_v2(tmp.path());
    let produced: Value = serde_json::from_str(&produced).unwrap();
    let (_, published) = published_disqualification_v2();
    for d in [&produced, &published] {
        let family = d["family"].as_str().unwrap();
        assert_eq!(family, "code.fix");
        assert!(!is_slice_id(family), "family `{family}` is a slice id");
        assert_ne!(family, PRODUCED_LAUNCHER_SLICE);
    }
    assert!(is_slice_id(PRODUCED_LAUNCHER_SLICE));
    assert!(!is_slice_id("s"));
    assert!(!is_slice_id("s31a"));
}

#[test]
fn published_disqualification_v2_digests_recompute_and_the_line_round_trips() {
    let (bytes, d) = published_disqualification_v2();

    let mut unsealed = d.clone();
    unsealed.as_object_mut().unwrap().remove("record_sha256");
    let mut canonical = String::new();
    write_canonical_json(&unsealed, &mut canonical);
    assert_eq!(
        d["record_sha256"].as_str().unwrap(),
        tier_drop_core::sha256_hex(canonical.as_bytes())
    );

    let mut evidence = produced_recording_order();
    assert_ne!(evidence[0], {
        let mut sorted = evidence.clone();
        sorted.sort();
        sorted[0].clone()
    });
    evidence.sort();
    evidence.dedup();
    let recorded: Vec<&str> = d["evidence"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap())
        .collect();
    assert_eq!(recorded, evidence);
    let material = format!(
        "{}|{}|{}",
        d["family"].as_str().unwrap(),
        d["tier"].as_str().unwrap(),
        evidence.join("|")
    );
    let digest = tier_drop_core::sha256_hex(material.as_bytes());
    assert_eq!(
        d["disqualification_id"].as_str().unwrap(),
        format!("dq-{}", &digest[..16])
    );

    assert_eq!(canonical_line(&d), bytes);
    let typed: tier_drop_core::Disqualification = serde_json::from_str(&bytes).unwrap();
    assert_eq!(
        canonical_line(&serde_json::to_value(&typed).unwrap()),
        bytes
    );
}

const ROUTE_PROMPT_KEYS: [&str; 7] = [
    "\"schema_version\":",
    "\"stage\":",
    "\"assigned_tier\":",
    "\"requires_approval\":",
    "\"tier_drop_proof\":",
    "\"handoff_context\":",
    "\"triggers\":",
];

fn write_route_tasks(dir: &Path) {
    let task = |id: &str, family: &str, shape: &str| {
        serde_json::json!({
            "task_id": id,
            "family": family,
            "shape": shape,
            "input_sha256": "0".repeat(64),
            "rights": { "process": true, "train": true, "send_remote": true, "export": true },
            "floors": [
                { "metric": "quality", "min": 0.9 },
                { "metric": "accuracy", "min": 0.9 },
                { "metric": "completeness", "min": 0.9 }
            ],
            "qos": { "availability_min": 0.99, "p95_latency_max_ms": 8000, "error_rate_max": 0.02 },
            "review": "strict",
            "metadata": {},
            "created_at": "2026-10-19T10:00:00Z"
        })
        .to_string()
    };
    std::fs::write(
        dir.join("classify.json"),
        task("t-classify", "ticket.priority", "classify"),
    )
    .unwrap();
    std::fs::write(
        dir.join("generate.json"),
        task("t-generate", "release_notes.draft", "generate"),
    )
    .unwrap();
    std::fs::write(
        dir.join("invoice.json"),
        task("t-invoice", "invoice.total_extract", "extract"),
    )
    .unwrap();
}

fn route_cmd<'a>(task: &'a str, ledger: Option<&'a str>) -> Vec<&'a str> {
    let mut args = vec!["route", "--task", task, "--registry", "registry.json"];
    if let Some(l) = ledger {
        args.extend(["--ledger", l]);
    }
    args
}

#[test]
fn route_prints_only_the_emitted_object_and_appends_the_record() {
    let tmp = TempDir::new("route");
    let dir = tmp.path();
    setup_files(dir);
    write_route_tasks(dir);
    let dry = run(dir, &route_cmd("generate.json", None), None);
    assert_eq!(code(&dry), 0, "{}", String::from_utf8_lossy(&dry.stdout));
    assert!(!dir.join("ledger").exists());
    let o = run(dir, &route_cmd("generate.json", Some("ledger")), None);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stdout));
    let text = String::from_utf8(o.stdout.clone()).unwrap();
    assert!(text.is_ascii());
    let positions: Vec<usize> = ROUTE_PROMPT_KEYS
        .iter()
        .map(|k| {
            text.find(k)
                .unwrap_or_else(|| panic!("{k} missing: {text}"))
        })
        .collect();
    assert!(positions.windows(2).all(|w| w[0] < w[1]), "{text}");
    let printed = stdout_json(&o);
    assert_eq!(printed.as_object().unwrap().len(), 7);
    assert_eq!(printed["stage"], "dispatch_to_outrider");
    assert_eq!(printed["assigned_tier"], "outrider-scout");
    assert_eq!(printed, stdout_json(&dry));
    let stored = lines(&dir.join("ledger/routes.jsonl"));
    assert_eq!(stored.len(), 1);
    let rec: Value = serde_json::from_str(&stored[0]).unwrap();
    assert_eq!(rec["schema_version"], "tier-drop.route_record/1");
    assert_eq!(rec["route"], printed);
    assert_eq!(rec["task_id"], "t-generate");
    assert_eq!(rec["family"], "release_notes.draft");
    let inputs_sha256 =
        tier_drop_core::sha256_hex(tier_drop_core::canonical_json(&rec["inputs"]).as_bytes());
    assert_eq!(rec["inputs_sha256"], inputs_sha256.as_str());
    assert_eq!(
        rec["route_id"],
        format!("rt-{}", &inputs_sha256[..16]).as_str()
    );
    let mut unsealed = rec.clone();
    unsealed.as_object_mut().unwrap().remove("record_sha256");
    assert_eq!(
        rec["record_sha256"],
        tier_drop_core::sha256_hex(tier_drop_core::canonical_json(&unsealed).as_bytes()).as_str()
    );
    assert_eq!(canonical_line(&rec), format!("{}\n", stored[0]));
    let decided_at = rec["decided_at"].as_str().unwrap();
    assert_eq!(decided_at.len(), 20);
    assert!(decided_at.ends_with('Z'));
    let show = run(
        dir,
        &["ledger", "show", "--ledger", "ledger", "--kind", "routes"],
        None,
    );
    assert_eq!(code(&show), 0);
    assert_eq!(stdout_json(&show)["routes"][0], rec);
    let verify = run(dir, &["ledger", "verify", "--ledger", "ledger"], None);
    assert_eq!(code(&verify), 0);
    assert!(stdout_json(&verify)["files"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["file"] == "routes.jsonl" && f["lines"] == 1));
}

#[test]
fn route_refuses_a_duplicate_route_id_naming_its_line() {
    let tmp = TempDir::new("route-dup");
    let dir = tmp.path();
    setup_files(dir);
    write_route_tasks(dir);
    for t in ["classify.json", "generate.json"] {
        let o = run(dir, &route_cmd(t, Some("ledger")), None);
        assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stdout));
    }
    let before = std::fs::read(dir.join("ledger/routes.jsonl")).unwrap();
    let second: Value = serde_json::from_str(&lines(&dir.join("ledger/routes.jsonl"))[1]).unwrap();
    let again = run(dir, &route_cmd("generate.json", Some("ledger")), None);
    assert_eq!(code(&again), 1);
    let out = stdout_json(&again);
    assert_eq!(out["ok"], false);
    assert_eq!(out["issues"][0]["code"], "duplicate_route_id");
    let message = out["issues"][0]["message"].as_str().unwrap();
    assert!(message.contains("routes.jsonl:2"), "{message}");
    assert!(
        message.contains(second["route_id"].as_str().unwrap()),
        "{message}"
    );
    assert_eq!(
        std::fs::read(dir.join("ledger/routes.jsonl")).unwrap(),
        before
    );
}

#[test]
fn ledger_verify_names_the_tampered_route_line() {
    let tmp = TempDir::new("route-tamper");
    let dir = tmp.path();
    setup_files(dir);
    write_route_tasks(dir);
    for t in ["classify.json", "invoice.json"] {
        let o = run(dir, &route_cmd(t, Some("ledger")), None);
        assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stdout));
    }
    let path = dir.join("ledger/routes.jsonl");
    let text = std::fs::read_to_string(&path).unwrap();
    let tampered = text.replacen(
        "\"assigned_tier\":\"specialized-slm\"",
        "\"assigned_tier\":\"system-1\"",
        1,
    );
    assert_ne!(tampered, text);
    std::fs::write(&path, tampered).unwrap();
    let o = run(dir, &["ledger", "verify", "--ledger", "ledger"], None);
    assert_eq!(code(&o), 1);
    let report = stdout_json(&o);
    let ms = report["mismatches"].as_array().unwrap();
    assert_eq!(ms.len(), 1);
    assert_eq!(ms[0]["location"], "routes.jsonl:2");
    assert_eq!(ms[0]["reason"], "record_sha256_mismatch");
    assert!(String::from_utf8_lossy(&o.stderr).contains("routes.jsonl:2"));
}

#[test]
fn route_validate_exits_1_naming_the_missing_proof() {
    let tmp = TempDir::new("route-validate");
    let dir = tmp.path();
    let route = |s1: Value| {
        serde_json::json!({
            "schema_version": "tier-drop.route/1",
            "stage": "pre_dispatch_extreme",
            "assigned_tier": "flash",
            "requires_approval": false,
            "tier_drop_proof": {
                "system_1_exclusion": s1,
                "specialized_slm_exclusion": "specialised: no_provisioned_candidates: none"
            },
            "handoff_context": null,
            "triggers": ["exact_change_specified"]
        })
        .to_string()
    };
    std::fs::write(dir.join("bad.json"), route(Value::Null)).unwrap();
    std::fs::write(
        dir.join("good.json"),
        route(Value::String("system_one: shape_mismatch: code".into())),
    )
    .unwrap();
    let bad = run(dir, &["route", "validate", "--route", "bad.json"], None);
    assert_eq!(code(&bad), 1);
    let out = stdout_json(&bad);
    assert_eq!(out["valid"], false);
    assert_eq!(out["issues"][0]["code"], "tier_drop_proof_missing");
    assert!(out["issues"][0]["message"]
        .as_str()
        .unwrap()
        .contains("system_1_exclusion"));
    let good = run(dir, &["route", "validate", "--route", "good.json"], None);
    assert_eq!(code(&good), 0, "{}", String::from_utf8_lossy(&good.stdout));
    assert_eq!(stdout_json(&good)["valid"], true);
    assert_eq!(code(&run(dir, &["route", "validate"], None)), 2);
    assert_eq!(
        code(&run(dir, &["route", "--registry", "registry.json"], None)),
        2
    );
}

const DECISION_EVIDENCE_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/decision-evidence-valid-1.jsonl"
);
const DECISION_EVIDENCE_FIXTURE_SHA256: &str =
    "1d6b7467c1b446fe51b2e71039580e4e60d2c2cf65c672407cd3764ffb07b38c";

fn decision_evidence_dir(name: &str) -> TempDir {
    let tmp = TempDir::new(name);
    let dir = tmp.path();
    setup_files(dir);
    write_route_tasks(dir);
    std::fs::copy(DECISION_EVIDENCE_FIXTURE, dir.join("evidence.jsonl")).unwrap();
    let o = run(dir, &["policy", "default"], None);
    let mut policy = stdout_json(&o);
    policy["decision_evidence"]["min_accuracy_lower"] = serde_json::json!("0.1");
    policy["decision_evidence"]["min_coverage"] = serde_json::json!("0.8");
    policy["decision_evidence"]["question_for_family"] =
        serde_json::json!({ "ticket.priority": "catalogue-checks" });
    std::fs::write(dir.join("evidence-policy.json"), policy.to_string()).unwrap();
    tmp
}

fn route_with_evidence(dir: &Path, registry: &str, ledger: Option<&str>) -> Output {
    let mut args = vec![
        "route",
        "--task",
        "classify.json",
        "--registry",
        registry,
        "--policy",
        "evidence-policy.json",
        "--decision-evidence",
        "evidence.jsonl",
    ];
    if let Some(l) = ledger {
        args.extend(["--ledger", l]);
    }
    run(dir, &args, None)
}

fn registry_with_clef_flash_jev(dir: &Path, deployment: &str, file: &str) {
    let mut registry: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("registry.json")).unwrap()).unwrap();
    if deployment == "omlx-mbp-test" {
        let mut test_deployment = registry["deployments"][0].clone();
        test_deployment["id"] = serde_json::json!("omlx-mbp-test");
        registry["deployments"]
            .as_array_mut()
            .unwrap()
            .push(test_deployment);
    }
    for model in registry["models"].as_array_mut().unwrap() {
        if model["id"] == "jev" {
            model["deployment_id"] = serde_json::json!(deployment);
            model["atlas_ref"] = serde_json::json!("model-atlas:clef-flash@2026.12.16-2");
        }
    }
    std::fs::write(dir.join(file), registry.to_string()).unwrap();
}

#[test]
fn decision_evidence_fixture_is_mister_clean_valid_1_at_c79bc68() {
    let bytes = std::fs::read(DECISION_EVIDENCE_FIXTURE).unwrap();
    assert_eq!(
        tier_drop_core::sha256_hex(&bytes),
        DECISION_EVIDENCE_FIXTURE_SHA256
    );
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(text.lines().count(), 27);
    assert_eq!(text.matches("\"record\":\"aggregate\"").count(), 6);
}

#[test]
fn newer_decision_evidence_version_is_refused() {
    let tmp = decision_evidence_dir("de-newer");
    let dir = tmp.path();
    let text = std::fs::read_to_string(dir.join("evidence.jsonl")).unwrap();
    let newer = text.replace(
        "\"schema\":\"mister-clean.decision-evidence/1\"",
        "\"schema\":\"mister-clean.decision-evidence/2\"",
    );
    assert_ne!(newer, text);
    std::fs::write(dir.join("evidence.jsonl"), newer).unwrap();
    let o = route_with_evidence(dir, "registry.json", Some("ledger"));
    assert_eq!(code(&o), 1, "{}", String::from_utf8_lossy(&o.stdout));
    let out = stdout_json(&o);
    let issues = out["issues"].as_array().unwrap();
    assert_eq!(issues.len(), 27);
    assert_eq!(issues[0]["code"], "decision_evidence_version_unsupported");
    let message = issues[0]["message"].as_str().unwrap();
    assert!(message.contains("line 1"), "{message}");
    assert!(
        message.contains("`mister-clean.decision-evidence/2`")
            && message.contains("mister-clean.decision-evidence/1"),
        "{message}"
    );
    assert!(!dir.join("ledger").exists());
}

#[test]
fn test_provider_never_qualifies_a_fleet_deployment() {
    let tmp = decision_evidence_dir("de-provider");
    let dir = tmp.path();
    let o = route_with_evidence(dir, "registry.json", None);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stdout));
    let printed = stdout_json(&o);
    assert_eq!(printed["assigned_tier"], "outrider-scout");
    let proof = printed["tier_drop_proof"]["system_1_exclusion"]
        .as_str()
        .unwrap();
    assert!(
        proof.starts_with("system_one: decision_evidence_not_qualified: "),
        "{proof}"
    );

    registry_with_clef_flash_jev(dir, "omlx-mbp", "fleet.json");
    let o = route_with_evidence(dir, "fleet.json", Some("ledger"));
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stdout));
    let printed = stdout_json(&o);
    assert_eq!(printed["assigned_tier"], "outrider-scout");
    let proof = printed["tier_drop_proof"]["system_1_exclusion"]
        .as_str()
        .unwrap();
    assert!(
        proof.contains("jev: no_counting_aggregate for question `catalogue-checks`"),
        "{proof}"
    );
    let stored = lines(&dir.join("ledger/routes.jsonl"));
    let rec: Value = serde_json::from_str(&stored[0]).unwrap();
    assert_eq!(rec["schema_version"], "tier-drop.route_record/2");
    assert_eq!(
        rec["inputs"]["decision_evidence_sha256"],
        DECISION_EVIDENCE_FIXTURE_SHA256
    );
    assert_eq!(
        rec["stage0"][0]["reason"],
        "decision_evidence_not_qualified"
    );
    let considered = rec["decision_evidence"].as_array().unwrap();
    assert_eq!(considered.len(), 1);
    assert_eq!(considered[0]["model_id"], Value::Null);
    assert_eq!(considered[0]["question_id"], "catalogue-checks");
    assert_eq!(considered[0]["split"], "sealed_holdout");
    assert_eq!(considered[0]["scoring"], "trained_head");
    assert_eq!(
        considered[0]["wilson_95"],
        serde_json::json!(["0.15003899", "0.84996101"])
    );
    assert_eq!(considered[0]["coverage"], "0.8");
    assert_eq!(considered[0]["qualified"], false);
    assert_eq!(
        considered[0]["why_not"],
        serde_json::json!(["no_registry_model"])
    );
    let verify = run(dir, &["ledger", "verify", "--ledger", "ledger"], None);
    assert_eq!(code(&verify), 0);

    registry_with_clef_flash_jev(dir, "omlx-mbp-test", "test-provider.json");
    let o = route_with_evidence(dir, "test-provider.json", None);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stdout));
    let printed = stdout_json(&o);
    assert_eq!(printed["assigned_tier"], "system-1");
}

fn refusal_issues(o: &Output) -> Vec<Value> {
    assert_eq!(code(o), 1, "{}", String::from_utf8_lossy(&o.stdout));
    stdout_json(o)["issues"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn altered_line(path: &Path, index: usize, from: &str, to: &str) -> (String, String) {
    let text = std::fs::read_to_string(path).unwrap();
    let mut rows: Vec<String> = text.lines().map(str::to_string).collect();
    let stored: Value = serde_json::from_str(&rows[index]).unwrap();
    let altered = rows[index].replacen(from, to, 1);
    assert_ne!(altered, rows[index], "`{from}` is not in the line");
    let recomputed =
        tier_drop_core::record_sha256(&serde_json::from_str::<Value>(&altered).unwrap());
    rows[index] = altered;
    std::fs::write(path, rows.join("\n") + "\n").unwrap();
    (
        stored["record_sha256"].as_str().unwrap().to_string(),
        recomputed,
    )
}

fn assert_refused_naming(issues: &[Value], location: &str, id: &str, digests: &(String, String)) {
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0]["code"], "record_sha256_mismatch");
    let message = issues[0]["message"].as_str().unwrap();
    for part in [location, id, digests.0.as_str(), digests.1.as_str()] {
        assert!(message.contains(part), "`{part}` missing from {message}");
    }
}

#[test]
fn altered_record_is_refused() {
    let plan_args = [
        "plan",
        "--task",
        "task.json",
        "--registry",
        "registry.json",
        "--ledger",
        "ledger",
    ];
    let tmp = TempDir::new("altered-attempt");
    let dir = tmp.path();
    run_walkthrough(dir);
    let attempts = lines(&dir.join("ledger/attempts.jsonl"));
    let second: Value = serde_json::from_str(&attempts[1]).unwrap();
    let digests = altered_line(
        &dir.join("ledger/attempts.jsonl"),
        1,
        "\"latency_ms\":55",
        "\"latency_ms\":65",
    );
    let id = second["attempt_id"].as_str().unwrap();
    assert_refused_naming(
        &refusal_issues(&run(dir, &plan_args, None)),
        "attempts.jsonl:2",
        id,
        &digests,
    );
    let decide = run(
        dir,
        &[
            "decide",
            "--task",
            "task.json",
            "--registry",
            "registry.json",
            "--ledger",
            "ledger",
        ],
        None,
    );
    assert_refused_naming(&refusal_issues(&decide), "attempts.jsonl:2", id, &digests);

    let tmp = TempDir::new("altered-dq");
    let dir = tmp.path();
    setup_files(dir);
    let o = run(
        dir,
        &[
            "disqualify",
            "--ledger",
            "ledger",
            "--registry",
            "registry.json",
            "--family",
            "ticket.priority",
            "--tier",
            "system_one",
            "--reason",
            "operator",
            "--evidence",
            "a-1",
            "--detail",
            "operator review",
        ],
        None,
    );
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stdout));
    let dq = stdout_json(&o);
    let digests = altered_line(
        &dir.join("ledger/disqualifications.jsonl"),
        0,
        "operator review",
        "operator reviewed",
    );
    assert_refused_naming(
        &refusal_issues(&run(dir, &plan_args, None)),
        "disqualifications.jsonl:1",
        dq["disqualification_id"].as_str().unwrap(),
        &digests,
    );

    let tmp = TempDir::new("altered-route");
    let dir = tmp.path();
    setup_files(dir);
    write_route_tasks(dir);
    let o = run(dir, &route_cmd("invoice.json", Some("ledger")), None);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stdout));
    let stored: Value = serde_json::from_str(&lines(&dir.join("ledger/routes.jsonl"))[0]).unwrap();
    let digests = altered_line(
        &dir.join("ledger/routes.jsonl"),
        0,
        "\"assigned_tier\":\"specialized-slm\"",
        "\"assigned_tier\":\"system-1\"",
    );
    let before = std::fs::read(dir.join("ledger/routes.jsonl")).unwrap();
    assert_refused_naming(
        &refusal_issues(&run(dir, &route_cmd("generate.json", Some("ledger")), None)),
        "routes.jsonl:1",
        stored["route_id"].as_str().unwrap(),
        &digests,
    );
    assert_eq!(
        std::fs::read(dir.join("ledger/routes.jsonl")).unwrap(),
        before
    );
}

const ATLAS_EXPORT_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/model-atlas-export-2026.12.16-2.json"
);
const FIXED_NOW: &str = "2026-12-16T12:00:00Z";

fn canary_route_key(provider_id: &str, wire_id: &str, question_id: &str) -> String {
    tier_drop_core::canonical_json(&serde_json::json!({
        "cache_state": "cold",
        "endpoint": "POST /v1/systemone",
        "identity": {
            "build": "trained decision head",
            "model": null,
            "reasoning": { "level": "provider_default", "param": null },
            "route": { "provider_id": provider_id, "wire_id": wire_id }
        },
        "question_id": question_id,
        "scoring": "trained_head",
        "source_sha256": "e".repeat(64),
        "split": "sealed_holdout",
        "structured_output": "json_schema",
        "temperature": null
    }))
}

fn canary_row(key: &str, state: &str, reason: Value, outcome: &str) -> Value {
    serde_json::json!({
        "route_key": key,
        "state": state,
        "streak": 0,
        "quarantine_reason": reason,
        "outcome": outcome,
        "now": "2026-12-16T09:00:00Z"
    })
}

fn freshness_dir(name: &str) -> TempDir {
    let tmp = TempDir::new(name);
    let dir = tmp.path();
    setup_files(dir);
    write_route_tasks(dir);
    std::fs::copy(ATLAS_EXPORT_FIXTURE, dir.join("export.json")).unwrap();
    let mut registry: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("registry.json")).unwrap()).unwrap();
    registry["schema_version"] = serde_json::json!("tier-drop.registry/3");
    for model in registry["models"].as_array_mut().unwrap() {
        let route = match model["id"].as_str() {
            Some("qwen-3.8-27b") => "route.omlx-mbp.qwen3-8-27b-oq4e-mtp",
            Some("deepseek-4.1-flash") => "route.deepseek.deepseek-flash",
            _ => continue,
        };
        model["atlas_route"] = serde_json::json!(format!("model-atlas:{route}@2026.12.16-2"));
    }
    std::fs::write(dir.join("registry3.json"), registry.to_string()).unwrap();
    let rows = serde_json::json!([
        canary_row(
            &canary_route_key("omlx-mbp", "qwen3.8-27b-oq4e-mtp", "q-1"),
            "quarantined",
            serde_json::json!("drift"),
            "drift"
        ),
        canary_row(
            &canary_route_key("omlx-mbp-test", "clef-flash", "q-1"),
            "quarantined",
            serde_json::json!("never_qualified"),
            "pass"
        ),
        canary_row(
            &canary_route_key("nowhere", "no-such-wire", "q-2"),
            "quarantined",
            serde_json::json!("stale"),
            "stale"
        ),
        canary_row(
            &canary_route_key("omlx-mbp-test", "s1-mini", "q-1"),
            "qualified",
            Value::Null,
            "pass"
        ),
    ]);
    std::fs::write(
        dir.join("status.json"),
        serde_json::to_string_pretty(&rows).unwrap(),
    )
    .unwrap();
    tmp
}

fn freshness_args<'a>(command: &'a str, status: &'a str) -> Vec<&'a str> {
    vec![
        command,
        "--task",
        "classify.json",
        "--registry",
        "registry3.json",
        "--ledger",
        "ledger",
        "--atlas-export",
        "export.json",
        "--canary-status",
        status,
        "--now",
        FIXED_NOW,
    ]
}

#[test]
fn quarantined_route_is_listed_never_dropped() {
    let tmp = freshness_dir("quarantine");
    let dir = tmp.path();
    let o = run(dir, &freshness_args("route", "status.json"), None);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stdout));
    let record: Value = serde_json::from_str(&lines(&dir.join("ledger/routes.jsonl"))[0]).unwrap();
    assert_eq!(record["schema_version"], "tier-drop.route_record/3");
    assert_eq!(record["decided_at"], FIXED_NOW);
    let freshness = &record["freshness"];
    assert_eq!(freshness["now"], FIXED_NOW);
    let listed: Vec<(Value, Value, Value, Value)> = freshness["quarantined"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| {
            (
                q["wire_id"].clone(),
                q["route_id"].clone(),
                q["model_ids"].clone(),
                q["reason"].clone(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        vec![
            (
                serde_json::json!("qwen3.8-27b-oq4e-mtp"),
                serde_json::json!("route.omlx-mbp.qwen3-8-27b-oq4e-mtp"),
                serde_json::json!(["qwen-3.8-27b"]),
                serde_json::json!("drift"),
            ),
            (
                serde_json::json!("clef-flash"),
                serde_json::json!("route.omlx-mbp-test.clef-flash"),
                serde_json::json!([]),
                serde_json::json!("never_qualified"),
            ),
            (
                serde_json::json!("no-such-wire"),
                Value::Null,
                serde_json::json!([]),
                serde_json::json!("stale"),
            ),
        ]
    );
    assert!(!record.to_string().contains("s1-mini"));
    let stale = freshness["stale"].as_array().unwrap();
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert_eq!(stale[0]["model_id"], "deepseek-4.1-flash");
    assert_eq!(stale[0]["route_id"], "route.deepseek.deepseek-flash");
    assert_eq!(stale[0]["age_days"], 44);
    let decide = run(dir, &freshness_args("decide", "status.json"), None);
    assert_eq!(
        code(&decide),
        0,
        "{}",
        String::from_utf8_lossy(&decide.stdout)
    );
    let decision = stdout_json(&decide);
    assert_eq!(decision["schema_version"], "tier-drop.routing_decision/4");
    assert_eq!(
        decision["freshness"]["quarantined"],
        freshness["quarantined"]
    );

    let mut rows: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("status.json")).unwrap()).unwrap();
    rows[0]["quarantine_reason"] = Value::Null;
    std::fs::write(dir.join("broken.json"), rows.to_string()).unwrap();
    let issues = refusal_issues(&run(dir, &freshness_args("route", "broken.json"), None));
    assert_eq!(issues[0]["code"], "canary_status_malformed");
    assert!(issues[0]["message"]
        .as_str()
        .unwrap()
        .contains("no quarantine_reason"));
}

#[test]
fn canary_status_file_missing_is_refused() {
    let tmp = freshness_dir("canary-missing");
    let dir = tmp.path();
    std::fs::create_dir_all(dir.join("a-directory")).unwrap();
    for named in ["missing-status.json", "a-directory"] {
        let o = run(dir, &freshness_args("route", named), None);
        assert_eq!(code(&o), 1, "{named}");
        let out = stdout_json(&o);
        assert_eq!(out["error"]["code"], "file_unreadable", "{out}");
        let message = out["error"]["message"].as_str().unwrap();
        assert!(message.contains("canary status"), "{message}");
        assert!(message.contains(named), "{message}");
        assert!(!dir.join("ledger/routes.jsonl").exists());
    }
    let o = run(dir, &freshness_args("decide", "missing-status.json"), None);
    assert_eq!(stdout_json(&o)["error"]["code"], "file_unreadable");
    assert!(!dir.join("ledger/decisions.jsonl").exists());
}

#[test]
fn route_names_an_atlas_route_only_with_the_export() {
    let tmp = freshness_dir("export-required");
    let dir = tmp.path();
    let o = run(
        dir,
        &[
            "route",
            "--task",
            "classify.json",
            "--registry",
            "registry3.json",
            "--now",
            FIXED_NOW,
        ],
        None,
    );
    assert_eq!(code(&o), 1);
    assert_eq!(stdout_json(&o)["error"]["code"], "atlas_export_required");
    for bad in ["2026-12-16T12:00:00+00:00", "2026-12-16T12:00:00"] {
        let o = run(
            dir,
            &[
                "route",
                "--task",
                "classify.json",
                "--registry",
                "registry.json",
                "--now",
                bad,
            ],
            None,
        );
        assert_eq!(code(&o), 2, "{bad}");
    }
}

fn write_route_inputs(dir: &Path, file: &str, body: Value) {
    let mut v = serde_json::json!({ "schema_version": "tier-drop.route_inputs/1", "static_metrics": null, "probe": null });
    for (k, val) in body.as_object().unwrap() {
        v[k] = val.clone();
    }
    std::fs::write(dir.join(file), v.to_string()).unwrap();
}

fn route_with_inputs(dir: &Path, task: &str, inputs: &str, ledger: Option<&str>) -> Output {
    let mut args = route_cmd(task, ledger);
    args.extend(["--inputs", inputs, "--now", FIXED_NOW]);
    run(dir, &args, None)
}

#[test]
fn route_inputs_flag_routes_stage_1_on_the_built_binary() {
    let tmp = TempDir::new("route-inputs");
    let dir = tmp.path();
    setup_files(dir);
    write_route_tasks(dir);
    let metrics = |files: u32, fan_out: u32, tags: &[&str]| serde_json::json!({ "static_metrics": { "named_file_count": files, "dependency_fan_out": fan_out, "tags": tags } });
    write_route_inputs(
        dir,
        "frontier.json",
        metrics(3, 2, &["security_critical_core"]),
    );
    write_route_inputs(
        dir,
        "flash.json",
        metrics(1, 0, &["exact_change_specified"]),
    );
    write_route_inputs(
        dir,
        "scout.json",
        metrics(1, 1, &["exact_change_specified"]),
    );
    write_route_inputs(
        dir,
        "probe.json",
        serde_json::json!({ "probe": { "probe_id": "probe-1", "core_success_bp": 300 } }),
    );
    write_route_inputs(
        dir,
        "too-high.json",
        serde_json::json!({ "probe": { "probe_id": "probe-1", "core_success_bp": 10001 } }),
    );
    for (file, stage, tier, last) in [
        (
            "frontier.json",
            "pre_dispatch_extreme",
            "frontier",
            "tag_security_critical_core",
        ),
        (
            "flash.json",
            "pre_dispatch_extreme",
            "flash",
            "exact_change_specified",
        ),
        (
            "scout.json",
            "dispatch_to_outrider",
            "outrider-scout",
            "not_extreme",
        ),
        (
            "probe.json",
            "pre_dispatch_extreme",
            "frontier",
            "probe_core_near_zero: core_success_bp=300",
        ),
    ] {
        let o = route_with_inputs(dir, "generate.json", file, Some("ledger"));
        assert_eq!(
            code(&o),
            0,
            "{file}: {}",
            String::from_utf8_lossy(&o.stdout)
        );
        let printed = stdout_json(&o);
        assert_eq!(printed["stage"], stage, "{file}");
        assert_eq!(printed["assigned_tier"], tier, "{file}");
        let triggers = printed["triggers"].as_array().unwrap();
        assert_eq!(triggers[0], "pre_llm_tiers_excluded");
        assert_eq!(triggers.last().unwrap(), last, "{file}");
    }
    let stored = lines(&dir.join("ledger/routes.jsonl"));
    assert_eq!(stored.len(), 4);
    for (line, file) in
        stored
            .iter()
            .zip(["frontier.json", "flash.json", "scout.json", "probe.json"])
    {
        let rec: Value = serde_json::from_str(line).unwrap();
        assert_eq!(rec["schema_version"], "tier-drop.route_record/4");
        let given: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join(file)).unwrap()).unwrap();
        assert_eq!(rec["inputs"]["route_inputs"], given, "{file}");
        assert_eq!(canonical_line(&rec), format!("{line}\n"));
    }
    let verify = run(dir, &["ledger", "verify", "--ledger", "ledger"], None);
    assert_eq!(
        code(&verify),
        0,
        "{}",
        String::from_utf8_lossy(&verify.stdout)
    );
    let without = run(dir, &route_cmd("generate.json", None), None);
    assert_eq!(stdout_json(&without)["triggers"][1], "no_stage_1_inputs");
    let refused = route_with_inputs(dir, "generate.json", "too-high.json", Some("ledger"));
    assert_eq!(code(&refused), 1);
    let error = &stdout_json(&refused)["error"];
    assert_eq!(error["code"], "invalid_route_inputs");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.contains("probe.core_success_bp") && message.contains("10001"),
        "{message}"
    );
    assert_eq!(lines(&dir.join("ledger/routes.jsonl")).len(), 4);
    let missing = route_with_inputs(dir, "generate.json", "absent.json", None);
    assert_eq!(code(&missing), 1);
    assert_eq!(stdout_json(&missing)["error"]["code"], "file_unreadable");
}

#[test]
fn disqualification_expiry_with_a_fractional_second_is_judged_as_an_instant() {
    let tmp = TempDir::new("dq-fractional");
    let dir = tmp.path();
    setup_files(dir);
    write_route_tasks(dir);
    let o = run(
        dir,
        &[
            "disqualify",
            "--ledger",
            "ledger",
            "--registry",
            "registry.json",
            "--family",
            "ticket.priority",
            "--tier",
            "system_one",
            "--reason",
            "operator",
            "--evidence",
            "a-0",
            "--detail",
            "operator review",
            "--expires-at",
            FIXED_NOW,
        ],
        None,
    );
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let id = stdout_json(&o)["disqualification_id"]
        .as_str()
        .unwrap()
        .to_string();
    let path = dir.join("ledger/disqualifications.jsonl");
    let reseal = |expires_at: &str| {
        let mut record: Value = serde_json::from_str(&lines(&path)[0]).unwrap();
        record["expires_at"] = Value::String(expires_at.to_string());
        let mut unsealed = record.clone();
        unsealed.as_object_mut().unwrap().remove("record_sha256");
        record["record_sha256"] = Value::String(tier_drop_core::sha256_hex(
            tier_drop_core::canonical_json(&unsealed).as_bytes(),
        ));
        std::fs::write(&path, canonical_line(&record)).unwrap();
    };
    let routed = || {
        let mut args = route_cmd("classify.json", Some("ledger"));
        args.extend(["--now", FIXED_NOW]);
        let o = run(dir, &args, None);
        assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stdout));
        std::fs::remove_file(dir.join("ledger/routes.jsonl")).unwrap();
        stdout_json(&o)
    };
    let fractional = "2026-12-16T12:00:00.5Z";
    assert!(fractional < FIXED_NOW);
    reseal(fractional);
    let verify = run(dir, &["ledger", "verify", "--ledger", "ledger"], None);
    assert_eq!(
        code(&verify),
        0,
        "{}",
        String::from_utf8_lossy(&verify.stdout)
    );
    let in_force = routed();
    assert_eq!(in_force["assigned_tier"], "outrider-scout", "{in_force}");
    let proof = in_force["tier_drop_proof"]["system_1_exclusion"]
        .as_str()
        .unwrap();
    assert!(
        proof.contains("system_one: disqualified:") && proof.contains(&id),
        "{proof}"
    );
    reseal("2026-12-16T11:59:59.5Z");
    let expired = routed();
    assert_eq!(expired["assigned_tier"], "system-1", "{expired}");
}
