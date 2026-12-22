use axon::{
    file,
    lifecycle::{
        Context, EntityId, Kind, Lifecycle, Recorder,
        record::{self, Current, Entry, Store},
    },
    location::Location,
};
use chrono::Utc;
use proptest::prelude::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{Arc, Barrier},
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root = fs::canonicalize(std::env::temp_dir()).unwrap();
        let git = isolated_git(&root)
            .env("LC_ALL", "C")
            .args(["rev-parse", "--git-dir"])
            .output()
            .unwrap();
        let git_error = String::from_utf8_lossy(&git.stderr);
        assert!(
            !root.ancestors().any(|path| {
                path.file_name() == Some(std::ffi::OsStr::new(".axon"))
                    || [".axon", ".git"].iter().any(|name| {
                        let marker = path.join(name);
                        match marker.symlink_metadata() {
                            Ok(_) => true,
                            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
                            Err(error) => panic!(
                                "cannot verify TMPDIR fixture boundary at {}: {error}",
                                marker.display()
                            ),
                        }
                    })
            }) && !git.status.success()
                && git_error.starts_with("fatal: not a git repository (or any"),
            "test fixtures require TMPDIR outside Git repositories and .axon stores: {}\n{git_error}",
            root.display(),
        );
        let path = root.join(format!(
            "axon-lifecycle-test-{:032x}",
            rand::random::<u128>()
        ));
        fs::create_dir(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
    fn command(&self) -> Command {
        command(&self.0)
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command().args(args).output().unwrap()
    }
    fn ok(&self, args: &[&str]) -> String {
        success(self.run(args))
    }
    fn accepted(&self, title: &str) -> String {
        self.ok(&["capture", "--label", "chore", "--accept", "--title", title])
            .split_whitespace()
            .next()
            .unwrap()
            .into()
    }
    fn init(&self) {
        self.ok(&["init", "t"]);
    }
    fn header(&self) -> PathBuf {
        self.0.join(".axon/header.json")
    }
    fn records_dir(&self) -> PathBuf {
        self.0.join(".axon/records")
    }
    fn store(&self) -> file::Store {
        Location::discover(&self.0, false).unwrap().open().unwrap()
    }
    /// The record set as the CLI reads it.
    fn records(&self) -> Store {
        self.store().read().unwrap().1
    }
    fn view(&self) -> record::View {
        self.records().view().unwrap()
    }
    /// The current value of a settled Entity.
    fn current(&self, id: &str) -> Current {
        self.view().current(&eid(id)).unwrap().clone()
    }
    /// The record files under `.axon/records/`, relative, sorted.
    fn record_files(&self) -> Vec<PathBuf> {
        record_files(&self.0)
    }
    /// Publishes records built in memory, as one batch under the writer's lock.
    fn publish(&self, entries: Vec<Entry>) {
        self.store().update(|_, _, _| Ok((entries, ()))).unwrap();
    }
}
fn record_files(root: &Path) -> Vec<PathBuf> {
    let base = root.join(".axon/records");
    let mut found = Vec::new();
    let Ok(subdirectories) = fs::read_dir(&base) else {
        return found;
    };
    for subdirectory in subdirectories {
        let subdirectory = subdirectory.unwrap();
        if !subdirectory.file_type().unwrap().is_dir() {
            found.push(
                subdirectory
                    .path()
                    .strip_prefix(&base)
                    .unwrap()
                    .to_path_buf(),
            );
            continue;
        }
        for file in fs::read_dir(subdirectory.path()).unwrap() {
            let path = file.unwrap().path();
            found.push(path.strip_prefix(&base).unwrap().to_path_buf());
        }
    }
    found.sort();
    found
}
/// Copies every record file of `from` into `to`: what a Git merge of two tracked stores does.
fn merge_records(from: &Path, to: &Path) {
    for relative in record_files(from) {
        let source = from.join(".axon/records").join(&relative);
        let destination = to.join(".axon/records").join(&relative);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(source, destination).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
/// A home for every axon a test runs, so approvals outside Git land in a scratch state
/// directory rather than the user's. One per test process; each store has its own file in it.
const SCRATCH_HOME: &str = "AXON_TEST_SCRATCH_HOME";
static HOME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
fn scratch_home() -> &'static Path {
    HOME.get_or_init(|| {
        // A test that reruns this binary passes its home on, so both see the same approvals.
        if let Some(home) = std::env::var_os(SCRATCH_HOME) {
            return PathBuf::from(home);
        }
        let home = fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!(
                "axon-lifecycle-home-{:032x}",
                rand::random::<u128>()
            ));
        fs::create_dir(&home).unwrap();
        // The process that made the home removes it when it exits.
        extern "C" fn remove_home() {
            if let Some(home) = HOME.get() {
                let _ = fs::remove_dir_all(home);
            }
        }
        unsafe { libc::atexit(remove_home) };
        home
    })
}
fn command(path: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_axon"));
    cmd.current_dir(path);
    cmd.env("HOME", scratch_home())
        .env_remove("XDG_STATE_HOME")
        .env_remove("XDG_DATA_HOME");
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(name);
        }
    }
    cmd.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null");
    for name in [
        "AXON_ACTOR",
        "AXON_SESSION_ID",
        "CODEX_THREAD_ID",
        "CODEX_SANDBOX",
        "CLAUDECODE",
        "CLAUDE_CODE",
        "CLAUDE_CODE_SESSION_ID",
        "ANTIGRAVITY_AGENT",
        "ANTIGRAVITY_ROOT_CONVERSATION_ID",
        "ANTIGRAVITY_CONVERSATION_ID",
        "AI_AGENT",
        "USER",
    ] {
        cmd.env_remove(name);
    }
    cmd
}
fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}
fn failure(output: Output) -> String {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    String::from_utf8(output.stderr).unwrap()
}
/// A `git` that ignores the caller's repository selection and configuration.
fn isolated_git(path: &Path) -> Command {
    let mut command = Command::new("git");
    command.current_dir(path);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null");
    command
}
fn git_output(path: &Path, args: &[&str]) -> Output {
    isolated_git(path).args(args).output().unwrap()
}
fn git(path: &Path, args: &[&str]) {
    success(git_output(path, args));
}
/// Git with a fixed identity and no hooks, for the operations that create commits.
fn git_integration(path: &Path, args: &[&str]) -> Output {
    let mut all = vec![
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.com",
        "-c",
        "core.hooksPath=/dev/null",
    ];
    all.extend_from_slice(args);
    git_output(path, &all)
}
/// A commit with a fixed identity and no hooks; `args` follows `commit`.
fn git_commit(path: &Path, args: &[&str]) {
    let mut all = vec!["commit"];
    all.extend_from_slice(args);
    success(git_integration(path, &all));
}
/// A linked worktree on a new branch cut from the main worktree's HEAD.
fn add_worktree(main: &Path, name: &str) -> Fixture {
    let linked = Fixture::new();
    git(
        main,
        &["worktree", "add", "-qb", name, linked.0.to_str().unwrap()],
    );
    linked
}
/// The ignored operation, as `axon init` displays it: the shown line, added to the ignore file
/// of this repository alone. The isolated template may carry no `info` directory yet.
fn ignore_store(root: &Path, line: &str) {
    let shown =
        String::from_utf8(git_output(root, &["rev-parse", "--git-path", "info/exclude"]).stdout)
            .unwrap();
    let exclude = root.join(shown.trim());
    fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    let mut rules = fs::read_to_string(&exclude).unwrap_or_default();
    rules.push_str(line);
    rules.push('\n');
    fs::write(&exclude, rules).unwrap();
}
/// The tracked operation, whose step `axon init` prints instead of applying it.
fn track_store(root: &Path) {
    git(root, &["add", ".axon"]);
}
fn context() -> Context {
    Context {
        at: Utc::now(),
        recorder: None,
    }
}
/// The random part of a generated ID: what follows its last hyphen.
fn random_part(id: &str) -> &str {
    id.rsplit('-').next().unwrap()
}
fn eid(value: &str) -> EntityId {
    value.to_string().try_into().unwrap()
}
fn current(title: &str) -> Current {
    Current {
        kind: Kind::Issue,
        lifecycle: Lifecycle::NotStarted,
        owner: None,
        title: title.into(),
        description: String::new(),
        label: axon::lifecycle::Label::Chore,
        condition: None,
        parent: None,
        needs: BTreeSet::new(),
    }
}
/// A registration record for a NotStarted Issue with a fixed ID, as a library caller makes it.
fn registration(records: &Store, id: &str) -> Entry {
    Entry::Record(records.create(eid(id), current(id), context()).unwrap())
}

#[test]
fn dependency_edits_reject_completion_cycles() {
    let f = Fixture::new();
    f.init();
    let a = f.accepted("A");
    let b = f.accepted("B");
    f.ok(&["dep", "add", &a, "--needs", &b]);
    assert_eq!(f.current(&a).needs, BTreeSet::from([eid(&b)]));
    assert!(failure(f.run(&["dep", "add", &b, "--needs", &a])).contains("completion cycle"));
    f.ok(&["dep", "rm", &a, "--needs", &b]);
    assert!(f.current(&a).needs.is_empty());
}

#[test]
fn lifecycle_transitions_apply_the_common_guards() {
    let f = Fixture::new();
    f.init();
    let a = f.accepted("A");
    f.ok(&["withdraw", &a]);
    assert_eq!(f.current(&a).lifecycle, Lifecycle::Undecided);
    f.ok(&["accept", &a]);
    assert_eq!(f.current(&a).lifecycle, Lifecycle::NotStarted);
    f.ok(&["start", &a]);
    assert_eq!(f.current(&a).lifecycle, Lifecycle::InProgress);
    f.ok(&["release", &a]);
    assert_eq!(f.current(&a).lifecycle, Lifecycle::NotStarted);
    f.ok(&["cancel", &a]);
    assert_eq!(f.current(&a).lifecycle, Lifecycle::Cancelled);
    f.ok(&["reconsider", &a]);
    assert_eq!(f.current(&a).lifecycle, Lifecycle::Undecided);
}

#[test]
fn parent_edits_apply_the_common_guards() {
    let f = Fixture::new();
    f.init();
    let a = f.accepted("A");
    f.ok(&["withdraw", &a]);
    let g = f
        .ok(&[
            "capture", "--label", "chore", "--kind", "group", "--title", "G",
        ])
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    f.ok(&["parent", "set", &a, "--parent", &g]);
    assert_eq!(f.current(&a).parent, Some(eid(&g)));
    assert!(f.ok(&["show", &g]).contains(&a));
    f.ok(&["parent", "unset", &a]);
    assert_eq!(f.current(&a).parent, None);
    f.ok(&["cancel", &g]);
    assert_eq!(f.current(&g).lifecycle, Lifecycle::Cancelled);
    assert!(
        failure(f.run(&["parent", "set", &a, "--parent", &g]))
            .contains("parent must be an unfinished Group")
    );
}
#[test]
fn file_descriptions_escape_terminal_controls() {
    let f = Fixture::new();
    f.init();
    let body = f.0.join("body.txt");
    fs::write(&body, "long\n本文\x1b[2J").unwrap();
    let id = f
        .ok(&[
            "capture",
            "--label",
            "chore",
            "--accept",
            "--title",
            "safe",
            "-F",
            body.to_str().unwrap(),
        ])
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    let show = f.ok(&["show", &id]);
    assert!(!show.contains('\x1b'));
    assert!(show.contains("Description:\nlong\n本文\\x1b[2J"));
}

#[test]
fn titles_reject_terminal_controls() {
    let f = Fixture::new();
    f.init();
    let id = f.accepted("safe");
    let rejected = failure(f.run(&["write", &id, "--title", "unsafe\x1b[2J"]));
    assert!(rejected.contains("control character"), "{rejected}");
    assert!(!rejected.contains('\x1b'));
}

#[test]
fn notes_accept_stdin() {
    let f = Fixture::new();
    f.init();
    let id = f.accepted("safe");
    let mut child = f
        .command()
        .args(["note", "add", &id, "-F", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all("stdin本文".as_bytes())
        .unwrap();
    success(child.wait_with_output().unwrap());
    assert!(f.ok(&["note", "list", &id]).contains("stdin本文"));
}

#[test]
fn write_and_note_reject_missing_or_conflicting_text_arguments() {
    let f = Fixture::new();
    f.init();
    let id = f.accepted("safe");
    assert!(
        failure(f.run(&["write", &id])).contains("write requires --title, --description or --file")
    );
    assert!(
        failure(f.run(&["note", "add", &id]))
            .contains("the following required arguments were not provided:\n  --message <MESSAGE>")
    );
    assert!(failure(f.run(&["write", &id, "-m", "x", "-F", "-"])).contains("cannot be used with"));
}

#[test]
fn completion_help_names_final_review() {
    let f = Fixture::new();
    assert!(f.ok(&["complete", "--help"]).contains("final review"));
}
#[test]
fn concurrent_captures_preserve_every_entity() {
    let f = Fixture::new();
    f.init();
    let children: Vec<_> = (0..8)
        .map(|n| {
            f.command()
                .args([
                    "capture",
                    "--label",
                    "chore",
                    "--accept",
                    "--title",
                    &format!("entity {n}"),
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let ids: BTreeSet<_> = children
        .into_iter()
        .map(|child| {
            let output = success(child.wait_with_output().unwrap());
            eid(output.split_whitespace().next().unwrap())
        })
        .collect();
    assert_eq!(ids.len(), 8);
    let records = f.records();
    assert_eq!(
        records.view().unwrap().known().collect::<BTreeSet<_>>(),
        ids.iter().collect()
    );
    for id in ids {
        assert_eq!(records.history(&id).unwrap().len(), 1);
    }
}
fn conflicted_issue_with_notes() -> Fixture {
    let f = Fixture::new();
    f.init();
    f.publish(vec![registration(&f.records(), "t-item")]);
    f.ok(&["start", "t-item"]);
    // Two copies of the store diverge: one completes the Issue, the other releases it.
    let left = Fixture::new();
    let right = Fixture::new();
    for side in [&left, &right] {
        fs::create_dir(side.0.join(".axon")).unwrap();
        fs::copy(f.header(), side.header()).unwrap();
        merge_records(&f.0, &side.0);
    }
    left.ok(&["complete", "t-item"]);
    left.ok(&["note", "add", "t-item", "-m", "same"]);
    right.ok(&["release", "t-item"]);
    right.ok(&["note", "add", "t-item", "-m", "same"]);
    merge_records(&right.0, &left.0);
    left
}

#[test]
fn concurrent_branches_are_read_as_a_conflict_that_stops_ordinary_operations() {
    let left = conflicted_issue_with_notes();
    let log = left.ok(&["log", "t-item"]);
    assert!(log.contains("Concurrent branch"), "{log}");
    assert!(log.contains("InProgress → Completed") && log.contains("InProgress → NotStarted"));
    assert!(log.contains("Conflicted: 2 heads"), "{log}");
    let notes = left.ok(&["note", "list", "t-item"]);
    assert_eq!(notes.matches("same").count(), 2);
    assert!(!notes.contains("Concurrent branch"));
    let show = left.ok(&["show", "t-item"]);
    assert!(show.contains("Issue  Conflicted  chore  t-item"), "{show}");
    assert!(show.contains("Conflicted\n"), "{show}");
    let list = left.run(&["list"]);
    assert!(list.status.success());
    assert!(String::from_utf8_lossy(&list.stderr).contains("axon storage check"));
    // A conflicted store accepts Notes and rejects everything else without a record.
    let before = left.record_files();
    let rejected = failure(left.run(&["start", "t-item"]));
    assert!(rejected.contains("conflicted"), "{rejected}");
    assert!(
        failure(left.run(&["capture", "--label", "chore", "--title", "blocked"]))
            .contains("conflicted Entities block")
    );
    assert_eq!(left.record_files(), before);
    left.ok(&["note", "add", "t-item", "-m", "still allowed"]);
}

#[test]
fn parallel_store_updates_preserve_notes_on_a_conflicted_entity() {
    let left = conflicted_issue_with_notes();
    left.ok(&["note", "add", "t-item", "-m", "still allowed"]);
    // Parallel writers of the same Entity both succeed: each adds its own record file.
    let barrier = Arc::new(Barrier::new(2));
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let root = left.0.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let mut store = Location::discover(&root, false).unwrap().open().unwrap();
                barrier.wait();
                store
                    .update(|_, records, _| {
                        let note =
                            records.add_note(&eid("t-item"), "parallel".into(), None, context())?;
                        Ok((vec![Entry::Note(note)], ()))
                    })
                    .unwrap();
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(left.records().notes_of(&eid("t-item")).len(), 5);
}
#[test]
fn log_marks_each_switch_between_concurrent_leaf_records() {
    let f = Fixture::new();
    f.init();
    let at = "2026-01-01T00:00:00Z".parse().unwrap();
    let records = Store::new();
    let created = records
        .create(
            eid("t-item"),
            current("t-item"),
            Context { at, recorder: None },
        )
        .unwrap();
    let created = Entry::Record(created);
    let parent = created.id().unwrap();
    let mut entries = vec![created];
    for reason in ["left", "middle", "right"] {
        entries.push(Entry::Record(record::Record {
            entity: eid("t-item"),
            kind: record::RecordKind::Transition(axon::lifecycle::Operation::Start),
            parents: BTreeSet::from([parent.clone()]),
            at,
            recorder: None,
            reason: Some(reason.into()),
            after: Current {
                lifecycle: Lifecycle::InProgress,
                ..current("t-item")
            },
        }));
    }
    f.publish(entries);
    let log = f.ok(&["log", "t-item"]);
    let lines: Vec<_> = log.lines().collect();
    assert_eq!(lines.len(), 7, "{log}");
    assert!(lines[0].contains("Created: NotStarted"), "{log}");
    for index in [2, 4] {
        assert_eq!(
            lines[index], "Concurrent branch (not ordered after the preceding record)",
            "{log}"
        );
    }
    let reasons: BTreeSet<_> = [1, 3, 5]
        .map(|index| {
            let line = lines[index];
            assert!(line.contains("NotStarted → InProgress"), "{log}");
            line.split("Reason: ").nth(1).unwrap()
        })
        .into_iter()
        .collect();
    assert_eq!(reasons, BTreeSet::from(["left", "middle", "right"]));
    assert_eq!(lines[6], "Conflicted: 3 heads", "{log}");
}
#[test]
fn log_names_an_edit_record_without_field_changes_and_its_reason() {
    let f = Fixture::new();
    f.init();
    let created = registration(&f.records(), "t-item");
    let mut parent = created.id().unwrap();
    f.publish(vec![created]);
    // Edit records with the parent's own values, as a storage migration may write them, and
    // an edit that changes the title and carries an operation reason.
    for (reason, title) in [
        (Some("copied from the earlier format"), "t-item"),
        (None, "t-item"),
        (Some("retitled"), "renamed"),
    ] {
        let edit = Entry::Record(record::Record {
            entity: eid("t-item"),
            kind: record::RecordKind::Edit,
            parents: BTreeSet::from([parent]),
            at: Utc::now(),
            recorder: None,
            reason: reason.map(Into::into),
            after: current(title),
        });
        parent = edit.id().unwrap();
        f.publish(vec![edit]);
    }
    let log = f.ok(&["log", "t-item"]);
    let lines: Vec<_> = log.lines().collect();
    assert_eq!(lines.len(), 4, "{log}");
    assert!(
        lines[1].ends_with("Edited: no field changes  Reason: copied from the earlier format"),
        "{log}"
    );
    assert!(lines[2].ends_with("Edited: no field changes"), "{log}");
    assert!(
        lines[3].ends_with("Edited: title  Reason: retitled"),
        "{log}"
    );
}
#[test]
fn a_store_with_a_formatter_reformatted_header_is_read() {
    let f = Fixture::new();
    f.ok(&["init", "my-long-project-prefix"]);
    let id = f.accepted("before formatting");
    let written = fs::read(f.header()).unwrap();
    assert_eq!(written.iter().filter(|&&byte| byte == b'\n').count(), 1);
    assert!(written.ends_with(b"}\n"));
    let store = record::decode_header(&written).unwrap().store;
    // What oxfmt 0.75.0 writes (2026-10-30) for a header longer than its line width of 100.
    let formatted = format!(
        "{{\n  \"format\": \"axon-records/v2\",\n  \"store\": \"{store}\",\n  \"prefix\": \"my-long-project-prefix\"\n}}\n"
    );
    fs::write(f.header(), &formatted).unwrap();
    assert!(f.ok(&["list"]).contains(&id));
    let added = f.accepted("after formatting");
    assert!(added.starts_with("my-long-project-prefix-"), "{added}");
    f.ok(&["storage", "check"]);
    assert_eq!(fs::read_to_string(f.header()).unwrap(), formatted);
}
#[test]
fn unsupported_corrupt_and_earlier_format_stores_are_rejected_without_changes() {
    for kind in ["wrong-format", "corrupt-header", "earlier-format"] {
        let f = Fixture::new();
        fs::create_dir(f.0.join(".axon")).unwrap();
        let path = match kind {
            "wrong-format" => {
                fs::write(
                    f.header(),
                    "{\"format\":\"axon-records/v3\",\"store\":\"store-1\",\"prefix\":\"t\"}\n",
                )
                .unwrap();
                f.header()
            }
            "corrupt-header" => {
                fs::write(f.header(), b"not a header").unwrap();
                f.header()
            }
            _ => {
                let state = f.0.join(".axon/state.jsonl");
                fs::write(&state, "{\"format\":\"axon-file/v1\",\"prefix\":\"t\"}\n").unwrap();
                state
            }
        };
        let before = fs::read(&path).unwrap();
        let error = failure(f.run(&["list"]));
        let reason = match kind {
            "wrong-format" => "store format \"axon-records/v3\" in ",
            "corrupt-header" => "corrupt header",
            _ => "not a store",
        };
        assert!(error.contains(reason), "{kind}: {error}");
        let error = failure(f.run(&["init"]));
        let reason = if kind == "earlier-format" {
            "not a store: no header.json beside"
        } else {
            "already initialized; init never repairs or replaces an existing store"
        };
        assert!(error.contains(reason), "{kind}: {error}");
        assert_eq!(before, fs::read(&path).unwrap(), "{kind}");
        assert!(!f.records_dir().exists(), "{kind}");
    }
}
#[test]
fn discovery_outside_git_and_git_boundary() {
    let f = Fixture::new();
    f.init();
    let id = f.accepted("outer");
    let nested = f.0.join("nested/deeper");
    fs::create_dir_all(nested.join(".axon")).unwrap();
    fs::write(nested.join(".axon/write.lock"), "").unwrap();
    assert!(success(command(&nested).args(["list"]).output().unwrap()).contains(&id));
    assert!(
        failure(command(&nested).args(["init"]).output().unwrap())
            .contains("already inside a management root")
    );
    // A file that is not the residue of an initialization stops discovery here.
    fs::write(nested.join(".axon/state.jsonl"), "").unwrap();
    assert!(failure(command(&nested).args(["list"]).output().unwrap()).contains("not a store"));
    fs::remove_file(nested.join(".axon/state.jsonl")).unwrap();
    git(&nested, &["init", "--quiet"]);
    assert!(failure(command(&nested).args(["list"]).output().unwrap()).contains("not initialized"));
    success(command(&nested).args(["init", "inner"]).output().unwrap());
    assert!(success(command(&nested).args(["list"]).output().unwrap()).is_empty());
    assert!(f.ok(&["list"]).contains(&id));
}
#[test]
fn concurrent_initialization_never_replaces_a_store() {
    let f = Fixture::new();
    let children: Vec<_> = (0..4)
        .map(|_| {
            f.command()
                .args(["init"])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let results: Vec<_> = children
        .into_iter()
        .map(|c| c.wait_with_output().unwrap())
        .collect();
    assert_eq!(results.iter().filter(|o| o.status.success()).count(), 1);
    assert!(!f.0.join(".axon/header.json.tmp").exists());
    f.store();
}
#[test]
fn broken_pipe_is_success_after_storage_is_applied() {
    let f = Fixture::new();
    f.init();
    // Close the only reader before spawn so the write must encounter EPIPE.
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let child = f
        .command()
        .args([
            "capture", "--label", "chore", "--accept", "--title", "retained",
        ])
        .stdout(Stdio::from(writer))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert!(out.stderr.is_empty());
    assert!(f.ok(&["list"]).contains("retained"));
}

#[test]
fn git_repository_paths_keep_trailing_whitespace() {
    let f = Fixture::new();
    let plain = f.0.join("repo");
    let spaced = f.0.join("repo ");
    for path in [&plain, &spaced] {
        fs::create_dir(path).unwrap();
        git(path, &["init", "--quiet"]);
        success(command(path).args(["init", "repo"]).output().unwrap());
    }
    success(
        command(&spaced)
            .args([
                "capture",
                "--label",
                "chore",
                "--accept",
                "--title",
                "only in spaced",
            ])
            .output()
            .unwrap(),
    );
    assert!(success(command(&plain).args(["list"]).output().unwrap()).is_empty());
    assert!(success(command(&spaced).args(["list"]).output().unwrap()).contains("only in spaced"));
    let identity = |root: &Path| {
        record::decode_header(&fs::read(root.join(".axon/header.json")).unwrap())
            .unwrap()
            .store
    };
    assert_ne!(identity(&plain), identity(&spaced));
}

#[cfg(unix)]
#[test]
fn broken_git_marker_blocks_ancestor_storage_fallback() {
    let f = Fixture::new();
    f.init();
    f.accepted("outer");
    let nested = f.0.join("nested");
    fs::create_dir(&nested).unwrap();
    std::os::unix::fs::symlink("missing-git-directory", nested.join(".git")).unwrap();
    let before = f.record_files();
    for args in [
        vec!["list"],
        vec!["init"],
        vec![
            "capture",
            "--label",
            "chore",
            "--accept",
            "--title",
            "must not reach outer",
        ],
    ] {
        assert!(
            failure(command(&nested).args(args).output().unwrap()).contains("Git discovery failed")
        );
    }
    assert_eq!(before, f.record_files());
}
#[cfg(unix)]
#[test]
fn initialization_path_never_emits_terminal_controls() {
    let f = Fixture::new();
    let path = f.0.join("repo\x1b[2J");
    fs::create_dir(&path).unwrap();
    let rejected = failure(command(&path).args(["init"]).output().unwrap());
    assert!(!rejected.contains('\x1b'));
    assert!(rejected.contains("repo\\x1b[2J"), "{rejected}");
    assert!(!path.join(".axon").exists());
    let out = success(command(&path).args(["init", "repo"]).output().unwrap());
    assert!(!out.contains('\x1b'));
    assert!(out.contains("repo\\x1b[2J"));
    assert!(path.join(".axon/header.json").is_file());
}

#[cfg(unix)]
#[test]
fn git_cannot_skip_a_broken_inner_marker_to_an_outer_repository() {
    let f = Fixture::new();
    git(&f.0, &["init", "--quiet"]);
    f.init();
    let nested = f.0.join("nested");
    fs::create_dir(&nested).unwrap();
    std::os::unix::fs::symlink("missing", nested.join(".git")).unwrap();
    let before = f.record_files();
    for args in [
        vec!["list"],
        vec!["init"],
        vec![
            "capture",
            "--label",
            "chore",
            "--accept",
            "--title",
            "wrong store",
        ],
    ] {
        assert!(
            failure(command(&nested).args(args).output().unwrap()).contains("Git discovery failed")
        );
    }
    assert_eq!(before, f.record_files());
}
#[test]
fn bare_repository_is_a_boundary_without_a_dot_git_entry() {
    let f = Fixture::new();
    f.init();
    let bare = f.0.join("bare.git");
    fs::create_dir(&bare).unwrap();
    git(&bare, &["init", "--bare", "--quiet"]);
    let before = f.record_files();
    // Below the repository's own directory, only an ancestor holds `HEAD`.
    for cwd in [bare.clone(), bare.join("refs/heads")] {
        for args in [
            vec!["list"],
            vec!["init"],
            vec![
                "capture",
                "--label",
                "chore",
                "--accept",
                "--title",
                "wrong store",
            ],
        ] {
            assert!(
                failure(command(&cwd).args(args).output().unwrap())
                    .contains("Git discovery failed")
            );
        }
    }
    assert_eq!(before, f.record_files());
}

#[test]
fn inherited_git_overrides_do_not_select_a_foreign_store() {
    let f = Fixture::new();
    let repo = f.0.join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "--quiet"]);
    success(command(&repo).args(["init"]).output().unwrap());
    let before = record_files(&repo);
    let outside = f.0.join("outside");
    fs::create_dir(&outside).unwrap();
    let out = command(&outside)
        .env("GIT_DIR", repo.join(".git"))
        .env("GIT_WORK_TREE", &repo)
        .env("GIT_COMMON_DIR", repo.join(".git"))
        .args([
            "capture",
            "--label",
            "chore",
            "--accept",
            "--title",
            "wrong store",
        ])
        .output()
        .unwrap();
    assert!(failure(out).contains("not initialized"));
    assert_eq!(before, record_files(&repo));
    success(
        command(&outside)
            .env("GIT_DIR", repo.join(".git"))
            .args(["init"])
            .output()
            .unwrap(),
    );
    assert!(outside.join(".axon/header.json").is_file());
    assert_eq!(before, record_files(&repo));
}

fn set_condition(f: &Fixture, id: &str, command: &str) {
    f.ok(&["condition", "set", id, "--command", command]);
}
fn new_entity(f: &Fixture, args: &[&str]) -> String {
    f.ok(args).split_whitespace().next().unwrap().into()
}

#[test]
fn candidate_sets_and_lazy_ancestor_evaluation_are_shared_only_within_invocation() {
    let f = Fixture::new();
    f.init();
    let root = new_entity(
        &f,
        &[
            "capture", "--label", "chore", "--kind", "group", "--accept", "--title", "root",
        ],
    );
    let nested = new_entity(
        &f,
        &[
            "capture", "--label", "chore", "--kind", "group", "--accept", "--title", "nested",
            "--parent", &root,
        ],
    );
    let dep = f.accepted("dependency");
    let child = new_entity(
        &f,
        &[
            "capture", "--label", "chore", "--accept", "--title", "child", "--parent", &nested,
            "--needs", &dep,
        ],
    );
    let draft = new_entity(
        &f,
        &[
            "capture", "--label", "chore", "--title", "draft", "--parent", &nested,
        ],
    );
    set_condition(&f, &root, "echo root >> observations; test -f open");
    set_condition(&f, &nested, "echo nested >> observations");
    set_condition(&f, &child, "echo child >> observations");
    set_condition(&f, &draft, "echo draft >> observations");
    let initial = f.ok(&["tasks"]);
    assert!(initial.contains(&dep));
    assert!(!initial.contains(&root));
    assert!(!initial.contains(&child));
    assert_eq!(
        fs::read_to_string(f.0.join("observations")).unwrap(),
        "root\n"
    );
    fs::write(f.0.join("open"), "").unwrap();
    fs::write(f.0.join("observations"), "").unwrap();
    let result = f.run(&["tasks", "--trace-conditions"]);
    assert!(result.status.success());
    let rows = String::from_utf8(result.stdout).unwrap();
    for id in [&root, &nested, &child, &dep] {
        assert!(rows.contains(id));
    }
    assert!(!rows.contains(&draft));
    assert!(
        rows.lines()
            .find(|s| s.starts_with(&child))
            .unwrap()
            .contains("Blocked")
    );
    assert_eq!(
        fs::read_to_string(f.0.join("observations")).unwrap(),
        "root\nnested\nchild\n"
    );
    let trace = String::from_utf8(result.stderr).unwrap();
    assert_eq!(trace.matches("Condition trace:").count(), 3);
    assert!(trace.find(&root).unwrap() < trace.find(&nested).unwrap());
    assert!(trace.find(&nested).unwrap() < trace.find(&child).unwrap());
    fs::write(f.0.join("observations"), "").unwrap();
    assert!(f.ok(&["proposals"]).contains(&draft));
    assert_eq!(
        fs::read_to_string(f.0.join("observations")).unwrap(),
        "root\nnested\ndraft\n"
    );
    f.ok(&["start", &dep]);
    f.ok(&["complete", &dep]);
    f.ok(&["start", &child]);
    fs::remove_file(f.0.join("open")).unwrap();
    fs::write(f.0.join("observations"), "").unwrap();
    // Working Groups are listed although they do not surface, and only the root is
    // evaluated because nothing below an unsurfaced ancestor is.
    let rows = f.ok(&["tasks"]);
    for id in [&root, &nested, &child] {
        assert!(rows.contains(id));
    }
    assert!(
        rows.lines()
            .filter(|s| s.starts_with(&root) || s.starts_with(&nested))
            .all(|s| s.contains("Group  InProgress  chore  "))
    );
    assert_eq!(
        fs::read_to_string(f.0.join("observations")).unwrap(),
        "root\n"
    );
    // A working Group's own condition is still evaluated, so its failure fails the list.
    set_condition(&f, &root, "exit 23");
    assert!(failure(f.run(&["tasks"])).contains("exit status: 23"));
    assert!(failure(f.run(&["proposals"])).contains("exit status: 23"));
}

#[test]
fn cli_candidate_counts_and_condition_calls_match_for_every_small_forest() {
    for children in 0usize..5 {
        for open in [false, true] {
            let f = Fixture::new();
            f.init();
            let root = new_entity(
                &f,
                &[
                    "capture", "--label", "chore", "--kind", "group", "--accept", "--title", "root",
                ],
            );
            set_condition(&f, &root, "echo root >> observations; test -f open");
            let gate = (children > 0).then(|| f.accepted("gate"));
            for index in 0..children {
                let title = format!("child-{index}");
                let mut args = vec![
                    "capture",
                    "--label",
                    "chore",
                    "--accept",
                    "--title",
                    title.as_str(),
                    "--parent",
                    root.as_str(),
                ];
                if index == 0 {
                    args.extend(["--needs", gate.as_ref().unwrap().as_str()]);
                }
                let child = new_entity(&f, &args);
                set_condition(&f, &child, &format!("echo {title} >> observations"));
            }
            if open {
                fs::write(f.0.join("open"), "").unwrap();
            }
            let store = f.records();
            let derived = store.view().unwrap();
            let view = axon::read::View::new(&store, &derived);
            let structured = axon::read::candidates::<axon::lifecycle::Error, bool>(
                &view,
                axon::lifecycle::CandidateList::Tasks,
                |_| true,
                |entity, _| Ok(entity != &eid(&root) || open),
                None,
            )
            .unwrap();
            let expected_calls = if open {
                std::iter::once("root".to_owned())
                    .chain((0..children).map(|index| format!("child-{index}")))
                    .collect::<Vec<_>>()
            } else {
                vec!["root".to_owned()]
            };
            for invocation in 1..=2 {
                let output = f.ok(&["tasks"]);
                for (line, row) in output.lines().zip(&structured) {
                    let fields: Vec<_> = line.split_whitespace().collect();
                    assert_eq!(fields[0], row.id.as_ref());
                    assert_eq!(fields[2], format!("{:?}", row.status));
                }
                assert_eq!(output.lines().count(), structured.len());
                let calls = fs::read_to_string(f.0.join("observations")).unwrap();
                let expected = expected_calls
                    .iter()
                    .map(|call| format!("{call}\n"))
                    .collect::<String>()
                    .repeat(invocation);
                assert_eq!(calls, expected);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    #[test]
    fn generated_proposals_match_forest_oracle_and_condition_calls(
        extras in proptest::collection::vec((any::<bool>(), any::<bool>()), 0..4),
        random_closed in any::<u16>(),
    ) {
        let f = Fixture::new();
        f.init();
        let root = new_entity(&f, &["capture", "--label", "chore", "--kind", "group", "--accept", "--title", "root"]);
        let nested = new_entity(&f, &["capture", "--label", "chore", "--kind", "group", "--accept", "--title", "nested", "--parent", &root]);
        let deep = new_entity(&f, &["capture", "--label", "chore", "--kind", "group", "--title", "deep", "--parent", &nested]);
        let other = new_entity(&f, &["capture", "--label", "chore", "--kind", "group", "--title", "other"]);
        let mut nodes = vec![
            (root.clone(), None, false),
            (nested.clone(), Some(0), false),
            (deep.clone(), Some(1), true),
            (other.clone(), None, true),
        ];
        let mut children = vec![
            ("draft-a".to_owned(), 2, true),
            ("draft-b".to_owned(), 2, true),
            ("other-draft".to_owned(), 3, true),
            ("accepted".to_owned(), 0, false),
        ];
        children.extend(extras.iter().enumerate().map(|(index, (nested, undecided))| {
            (format!("extra-{index}"), if *nested { 2 } else { 3 }, *undecided)
        }));
        for (title, parent, undecided) in children {
            let mut args = vec!["capture", "--label", "chore", "--title", title.as_str(), "--parent", nodes[parent].0.as_str()];
            if !undecided { args.push("--accept"); }
            let id = new_entity(&f, &args);
            nodes.push((id, Some(parent), undecided));
        }
        for (index, (id, _, _)) in nodes.iter().enumerate() {
            set_condition(&f, id, &format!(
                "echo {index} >> observations; if test -f fail-{index}; then exit 23; fi; test ! -f closed-{index}"
            ));
        }
        let records = f.records();
        let derived = records.view().unwrap();
        let view = axon::read::View::new(&records, &derived);

        // Every generated forest runs each required failure and short-circuit class.
        for (closed, failed) in [
            (vec![0], None),
            (vec![1], None),
            (vec![4], None),
            (vec![], None),
            ((0..nodes.len()).filter(|index| random_closed & (1 << index) != 0).collect(), None),
            (vec![], Some(0)),
            (vec![], Some(1)),
            (vec![], Some(4)),
            (vec![], Some(5)),
        ] {
            for index in 0..nodes.len() {
                let _ = fs::remove_file(f.0.join(format!("closed-{index}")));
                let _ = fs::remove_file(f.0.join(format!("fail-{index}")));
            }
            for index in &closed { fs::write(f.0.join(format!("closed-{index}")), "").unwrap(); }
            if let Some(index) = failed { fs::write(f.0.join(format!("fail-{index}")), "").unwrap(); }

            let mut evaluated = BTreeSet::new();
            let mut expected_calls = Vec::new();
            let mut expected_rows = Vec::new();
            let mut expected_error = false;
            for index in 0..nodes.len() {
                if !nodes[index].2 { continue; }
                let mut chain = vec![index];
                let mut parent = nodes[index].1;
                while let Some(ancestor) = parent {
                    chain.push(ancestor);
                    parent = nodes[ancestor].1;
                }
                chain.reverse();
                let mut visible = true;
                for ancestor in chain {
                    if evaluated.insert(ancestor) { expected_calls.push(ancestor); }
                    if failed == Some(ancestor) { expected_error = true; break; }
                    if closed.contains(&ancestor) { visible = false; break; }
                }
                if expected_error { break; }
                if visible { expected_rows.push(nodes[index].0.clone()); }
            }
            let expected_log = expected_calls.iter().map(|index| format!("{index}\n")).collect::<String>();
            let mut structured_calls = Vec::new();
            let structured = axon::read::candidates::<axon::Error, bool>(
                &view, axon::lifecycle::CandidateList::Proposals, |_| true,
                |entity, command| {
                    let index = nodes.iter().position(|node| &eid(&node.0) == entity).unwrap();
                    assert_eq!(command, format!("echo {index} >> observations; if test -f fail-{index}; then exit 23; fi; test ! -f closed-{index}"));
                    structured_calls.push(index);
                    if failed == Some(index) { Err(axon::Error::Invalid("condition failed".into())) }
                    else { Ok(!closed.contains(&index)) }
                }, None,
            );
            prop_assert_eq!(structured_calls, expected_calls);
            let structured_rows = if expected_error { prop_assert!(structured.is_err()); Vec::new() }
            else {
                let rows = structured.unwrap();
                let ids = rows.iter().map(|row| row.id.to_string()).collect::<Vec<_>>();
                prop_assert_eq!(ids, expected_rows.clone());
                rows.iter().map(|row| (row.id.to_string(), format!("{:?}", row.status))).collect::<Vec<_>>()
            };

            for invocation in 1..=2 {
                let output = f.run(&["proposals"]);
                if expected_error {
                    prop_assert!(failure(output).contains("exit status: 23"));
                } else {
                    let rows = success(output);
                    let display_rows = rows.lines().map(|line| {
                        let fields = line.split_whitespace().collect::<Vec<_>>();
                        (fields[0].to_owned(), fields[2].to_owned())
                    }).collect::<Vec<_>>();
                    let ids = display_rows.iter().map(|row| row.0.clone()).collect::<Vec<_>>();
                    prop_assert_eq!(ids, expected_rows.clone());
                    prop_assert_eq!(display_rows, structured_rows.clone());
                }
                let calls = fs::read_to_string(f.0.join("observations")).unwrap();
                prop_assert_eq!(calls, expected_log.repeat(invocation));
            }
            fs::remove_file(f.0.join("observations")).unwrap();
        }
    }
}

#[test]
fn conditions_preserve_saved_state_and_explicit_operations_never_evaluate() {
    let f = Fixture::new();
    f.init();
    let root = new_entity(
        &f,
        &[
            "capture", "--label", "chore", "--kind", "group", "--accept", "--title", "root",
        ],
    );
    let id = new_entity(
        &f,
        &[
            "capture", "--label", "chore", "--title", "item", "--parent", &root,
        ],
    );
    let script = "echo executed >> forbidden; exit 23";
    set_condition(&f, &root, script);
    set_condition(&f, &id, script);
    for args in [
        vec!["list"],
        vec!["show", &id],
        vec!["log", &id],
        vec!["note", "list", &id],
    ] {
        f.ok(&args);
    }
    f.ok(&["accept", &id]);
    f.ok(&["withdraw", &id]);
    f.ok(&["accept", &id]);
    f.ok(&["start", &id]);
    f.ok(&["release", &id]);
    f.ok(&["cancel", &id]);
    set_condition(&f, &id, script);
    f.ok(&["reconsider", &id]);
    f.ok(&["write", &id, "--title", "changed"]);
    f.ok(&["parent", "unset", &id]);
    f.ok(&["parent", "set", &id, "--parent", &root]);
    f.ok(&["accept", &id]);
    f.ok(&["start", &id]);
    f.ok(&["complete", &id]);
    f.ok(&["reopen", &id]);
    f.ok(&["start", &id]);
    f.ok(&["complete", &id]);
    f.ok(&["complete", &root]);
    f.ok(&["reopen", &root]);
    f.ok(&["complete", &root]);
    set_condition(&f, &id, "exit 2");
    f.ok(&["condition", "unset", &id]);
    f.ok(&["note", "add", &id, "-m", "supplement"]);
    assert!(!f.0.join("forbidden").exists());
    let before = f.records();
    assert!(f.ok(&["tasks"]).is_empty());
    assert!(f.ok(&["proposals"]).is_empty());
    assert!(
        failure(f.run(&["condition", "set", &id, "--command", " "])).contains("empty condition")
    );
    assert_eq!(f.records(), before);
}

#[test]
fn condition_results_diagnostics_and_repair_do_not_publish_partial_rows() {
    let f = Fixture::new();
    f.init();
    let ongoing = f.accepted("ongoing");
    f.ok(&["start", &ongoing]);
    let id = f.accepted("condition");
    set_condition(
        &f,
        &id,
        "printf '\\033bad\\377'; printf problem >&2; exit 23",
    );
    let before = f.records();
    let error = failure(f.run(&["tasks", "--trace-conditions"]));
    for text in [
        &id,
        f.0.to_str().unwrap(),
        "exit status: 23",
        "\\x1bbad�",
        "problem",
    ] {
        assert!(error.contains(text), "{error}");
    }
    assert!(!error.contains("Condition trace:"));
    assert_eq!(f.records(), before);
    set_condition(&f, &id, "exit 1");
    let out = f.run(&["tasks", "--trace-conditions"]);
    assert!(!String::from_utf8(out.stdout).unwrap().contains(&id));
    let trace = String::from_utf8(out.stderr).unwrap();
    assert!(trace.contains("not satisfied (exit 1)"));
    assert_eq!(trace.matches("(empty)").count(), 2);
    set_condition(&f, &id, "echo ignored; echo ignored >&2; exit 0");
    let out = f.run(&["tasks"]);
    assert!(out.status.success() && out.stderr.is_empty());
    assert!(!String::from_utf8(out.stdout).unwrap().contains("ignored"));
    set_condition(&f, &id, "echo signal-detail >&2; kill -TERM $$");
    assert!(failure(f.run(&["tasks"])).contains("signal-detail"));
    f.ok(&["condition", "unset", &id]);
    assert!(f.ok(&["tasks"]).contains(&id));
}

fn wait_pid(path: &Path) -> i32 {
    let start = std::time::Instant::now();
    loop {
        if let Ok(text) = fs::read_to_string(path)
            && let Ok(pid) = text.trim().parse()
        {
            return pid;
        }
        assert!(
            start.elapsed().as_secs() < 10,
            "PID not ready: {}",
            path.display()
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
fn assert_process_gone(pid: i32) {
    let start = std::time::Instant::now();
    loop {
        if unsafe { libc::kill(pid, 0) } == -1 {
            return;
        }
        let output = Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        if String::from_utf8_lossy(&output.stdout)
            .trim()
            .starts_with('Z')
        {
            return;
        }
        assert!(start.elapsed().as_secs() < 5, "process {pid} remains");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
// The socket closes on unwind or SIGKILL without signalling a possibly reused PID.
struct ConditionProcess {
    child: std::process::Child,
    connection: Option<std::net::TcpStream>,
}
impl ConditionProcess {
    fn start(f: &Fixture, timeout: &str) -> Self {
        Self::start_with_lifetime(f, timeout, std::time::Duration::from_secs(30))
    }
    /// `lifetime` bounds the descendant fixture on its own, even without this supervisor.
    fn start_with_lifetime(f: &Fixture, timeout: &str, lifetime: std::time::Duration) -> Self {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let child = f
            .command()
            .args(["tasks", "--condition-timeout", timeout])
            .env(
                "AXON_TEST_ADDRESS",
                listener.local_addr().unwrap().to_string(),
            )
            .env("AXON_TEST_EXE", std::env::current_exe().unwrap())
            .env("AXON_TEST_LIFETIME_MS", lifetime.as_millis().to_string())
            .env("LLVM_PROFILE_FILE", "/dev/null")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut process = Self {
            child,
            connection: None,
        };
        let start = std::time::Instant::now();
        loop {
            match listener.accept() {
                Ok((mut connection, _)) => {
                    connection.set_nonblocking(false).unwrap();
                    connection
                        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                        .unwrap();
                    let mut ready = [0];
                    connection.read_exact(&mut ready).unwrap();
                    process.connection = Some(connection);
                    return process;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(start.elapsed().as_secs() < 20, "condition did not connect");
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(error) => panic!("condition connection failed: {error}"),
            }
        }
    }

    fn output(&mut self) -> Output {
        use std::io::Read;
        let start = std::time::Instant::now();
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(start.elapsed().as_secs() < 20, "Axon did not exit");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        self.child
            .stdout
            .take()
            .unwrap()
            .read_to_end(&mut stdout)
            .unwrap();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_end(&mut stderr)
            .unwrap();
        Output {
            status,
            stdout,
            stderr,
        }
    }
}
impl Drop for ConditionProcess {
    fn drop(&mut self) {
        self.connection.take();
        // Child retains ownership until wait; no signals are sent to PID-file values.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn set_process_condition(f: &Fixture) {
    f.init();
    let id = f.accepted("interrupt");
    set_condition(
        f,
        &id,
        "echo $$ > shell-pid; \"$AXON_TEST_EXE\" --exact condition_process_fixture --ignored </dev/null >/dev/null 2>/dev/null & wait",
    );
}

#[test]
#[ignore = "subprocess fixture"]
fn condition_process_fixture() {
    use std::io::{Read, Write};
    unsafe {
        libc::signal(libc::SIGTERM, libc::SIG_IGN);
    }
    let mut connection =
        std::net::TcpStream::connect(std::env::var("AXON_TEST_ADDRESS").unwrap()).unwrap();
    let lifetime = std::env::var("AXON_TEST_LIFETIME_MS")
        .unwrap()
        .parse()
        .unwrap();
    connection
        .set_read_timeout(Some(std::time::Duration::from_millis(lifetime)))
        .unwrap();
    fs::write("descendant-pid", std::process::id().to_string()).unwrap();
    connection.write_all(&[1]).unwrap();
    let result = connection.read(&mut [0]);
    assert!(
        matches!(result, Ok(0))
            || result.is_err_and(|error| matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ))
    );
}

#[test]
fn condition_timeout_and_ctrl_c_terminate_shell_and_descendants() {
    let f = Fixture::new();
    set_process_condition(&f);
    let before = f.records();
    for interrupt in [false, true] {
        let start = std::time::Instant::now();
        // Axon's timeout starts before the descendant fixture can announce readiness.
        let mut process = ConditionProcess::start(&f, "10s");
        let shell = wait_pid(&f.0.join("shell-pid"));
        let descendant = wait_pid(&f.0.join("descendant-pid"));
        assert_eq!(unsafe { libc::getpgid(descendant) }, shell);
        if interrupt {
            assert_eq!(
                unsafe { libc::kill(process.child.id() as i32, libc::SIGINT) },
                0
            );
        }
        let error = failure(process.output());
        assert!(
            error.contains(if interrupt {
                "interrupted by Ctrl-C"
            } else {
                "timed out after 10s"
            }),
            "{error}"
        );
        assert!(
            error.contains("TERM followed by KILL after 1s grace"),
            "{error}"
        );
        assert_process_gone(shell);
        assert_process_gone(descendant);
        // All assertions precede cleanup and the descendant's independent 30s limit.
        assert!(start.elapsed().as_secs() < 20);
        assert_eq!(f.records(), before);
    }
}

#[test]
fn condition_fixture_unwind_closes_descendants() {
    let f = Fixture::new();
    set_process_condition(&f);
    let result = std::panic::catch_unwind(|| {
        let _process = ConditionProcess::start(&f, "10s");
        panic!("intentional failure after condition startup");
    });
    let panic = result.unwrap_err();
    assert_eq!(
        panic.downcast_ref::<&str>(),
        Some(&"intentional failure after condition startup")
    );
    assert_process_gone(wait_pid(&f.0.join("shell-pid")));
    assert_process_gone(wait_pid(&f.0.join("descendant-pid")));
}

#[test]
#[ignore = "subprocess fixture"]
fn condition_owner_fixture() {
    let f = Fixture(PathBuf::from(std::env::var_os("AXON_TEST_ROOT").unwrap()));
    let _process = ConditionProcess::start(&f, "10s");
    fs::write(f.0.join("owner-ready"), std::process::id().to_string()).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(30));
}

#[test]
fn condition_fixture_survives_owner_kill_without_leaking() {
    let f = Fixture::new();
    set_process_condition(&f);
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "condition_owner_fixture", "--ignored"])
        .env("AXON_TEST_ROOT", &f.0)
        .env(SCRATCH_HOME, scratch_home())
        .env("LLVM_PROFILE_FILE", "/dev/null")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut owner = ConditionProcess {
        child,
        connection: None,
    };
    wait_pid(&f.0.join("owner-ready"));
    owner.child.kill().unwrap();
    owner.child.wait().unwrap();
    assert_process_gone(wait_pid(&f.0.join("shell-pid")));
    assert_process_gone(wait_pid(&f.0.join("descendant-pid")));
}

#[test]
fn condition_fixture_has_an_independent_lifetime_limit() {
    let f = Fixture::new();
    set_process_condition(&f);
    let lifetime = std::time::Duration::from_secs(5);
    let mut process = ConditionProcess::start_with_lifetime(&f, "60s", lifetime);
    let shell = wait_pid(&f.0.join("shell-pid"));
    let descendant = wait_pid(&f.0.join("descendant-pid"));
    // Removing the supervisor leaves only the fixture's own deadline; keep the socket open.
    process.child.kill().unwrap();
    process.child.wait().unwrap();
    std::thread::sleep(lifetime);
    assert_process_gone(shell);
    assert_process_gone(descendant);
}

#[test]
fn candidate_help_explains_condition_execution() {
    let f = Fixture::new();
    let help = f.ok(&["tasks", "--help"]);
    for text in [
        "--condition-timeout",
        "--trace-conditions",
        "30",
        "/bin/sh",
        "64 KiB",
        "TERM",
        "KILL",
    ] {
        assert!(help.contains(text));
    }
}

#[test]
fn trace_sink_failure_stops_output_after_evaluating_conditions() {
    let f = Fixture::new();
    f.init();
    let id = f.accepted("trace");
    set_condition(&f, &id, "echo ran >> observed");
    let mut cmd = f.command();
    cmd.args(["tasks", "--trace-conditions"]);
    // Linux sets close-on-exec atomically; macOS sets it after creation, leaving an inheritance window.
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let out = cmd.stderr(Stdio::from(writer)).output().unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    assert_eq!(fs::read_to_string(f.0.join("observed")).unwrap(), "ran\n");
}

#[test]
fn condition_uses_management_root_and_inherits_environment() {
    let f = Fixture::new();
    f.init();
    let id = f.accepted("cwd");
    set_condition(
        &f,
        &id,
        "pwd; test \"$AXON_TEST_CONDITION\" = inherited; test -f local-file",
    );
    fs::write(f.0.join("local-file"), "").unwrap();
    fs::create_dir(f.0.join("subdir")).unwrap();
    let out = command(&f.0.join("subdir"))
        .env("AXON_TEST_CONDITION", "inherited")
        .args(["tasks", "--trace-conditions"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout).unwrap().contains(&id));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains(&format!("cwd: {}", f.0.display()))
    );
}

#[test]
fn recorder_is_automatic_durable_optional_and_not_an_operation_guard() {
    let f = Fixture::new();
    f.init();
    let created = success(
        f.command()
            .env("CODEX_THREAD_ID", "original-session")
            .args([
                "capture",
                "--label",
                "chore",
                "--accept",
                "--title",
                "provenance",
            ])
            .output()
            .unwrap(),
    );
    let id = created.split_whitespace().next().unwrap();
    success(f.command().args(["start", id]).output().unwrap());
    success(
        f.command()
            .env("CODEX_SANDBOX", "seatbelt")
            .args(["note", "add", id, "-m", "partial metadata"])
            .output()
            .unwrap(),
    );
    success(
        f.command()
            .env("AXON_ACTOR", "another-worker")
            .args(["complete", id])
            .output()
            .unwrap(),
    );
    let normal = f.ok(&["log", id]);
    assert!(normal.contains("codex"));
    assert!(!normal.contains("original-session"));
    let details = success(
        f.command()
            .env("CODEX_THREAD_ID", "current-session")
            .args(["log", id, "--recorder-details"])
            .output()
            .unwrap(),
    );
    assert!(details.contains(r#"data: {"session_id":"original-session"}"#));
    assert!(!details.contains("current-session"));
    assert!(details.contains("another-worker  data: {}"));
    let notes = f.ok(&["note", "list", id, "--recorder-details"]);
    assert!(notes.contains("codex  data: {}"));
    let records = f.records();
    let history = records.history(&eid(id)).unwrap();
    assert_eq!(history.len(), 3);
    assert!(history[1].1.recorder.is_none());
    assert_eq!(
        history[0].1.recorder.as_ref().unwrap().data["session_id"],
        "original-session"
    );
}

#[cfg(unix)]
#[test]
fn non_utf8_recorder_environment_does_not_block_writes() {
    use std::os::unix::ffi::OsStringExt;
    let f = Fixture::new();
    f.init();
    let invalid = std::ffi::OsString::from_vec(vec![0xff]);
    let created = success(
        f.command()
            .env("AXON_ACTOR", &invalid)
            .env("CODEX_THREAD_ID", &invalid)
            .args(["capture", "--label", "chore", "--title", "unknown recorder"])
            .output()
            .unwrap(),
    );
    let id = created.split_whitespace().next().unwrap();
    success(
        f.command()
            .env("AXON_ACTOR", "custom")
            .env("AXON_SESSION_ID", &invalid)
            .args(["note", "add", id, "-m", "still saved"])
            .output()
            .unwrap(),
    );
    success(
        f.command()
            .env("CLAUDECODE", "1")
            .env("CLAUDE_CODE_SESSION_ID", &invalid)
            .args(["note", "add", id, "-m", "saved from claude code"])
            .output()
            .unwrap(),
    );
    let invalid_ag_marker = success(
        f.command()
            .env("ANTIGRAVITY_AGENT", &invalid)
            .env("ANTIGRAVITY_ROOT_CONVERSATION_ID", "ignored-root")
            .env("ANTIGRAVITY_CONVERSATION_ID", "ignored-conv")
            .args(["note", "add", id, "-m", "invalid antigravity marker"])
            .output()
            .unwrap(),
    );
    let invalid_ag_marker = invalid_ag_marker.split_whitespace().nth(2).unwrap();
    let fallback_ag = success(
        f.command()
            .env("ANTIGRAVITY_AGENT", "1")
            .env("ANTIGRAVITY_ROOT_CONVERSATION_ID", &invalid)
            .env("ANTIGRAVITY_CONVERSATION_ID", "fallback-session")
            .args(["note", "add", id, "-m", "antigravity fallback"])
            .output()
            .unwrap(),
    );
    let fallback_ag = fallback_ag.split_whitespace().nth(2).unwrap();
    let empty_ag = success(
        f.command()
            .env("ANTIGRAVITY_AGENT", "1")
            .env("ANTIGRAVITY_ROOT_CONVERSATION_ID", &invalid)
            .env("ANTIGRAVITY_CONVERSATION_ID", &invalid)
            .args(["note", "add", id, "-m", "antigravity empty data"])
            .output()
            .unwrap(),
    );
    let empty_ag = empty_ag.split_whitespace().nth(2).unwrap();
    assert!(f.ok(&["log", id, "--recorder-details"]).contains("—"));
    let notes = f.ok(&["note", "list", id, "--recorder-details"]);
    assert!(notes.contains("custom  data: {}"));
    assert!(notes.contains("claude-code  data: {}"));
    let shown_invalid_marker = f.ok(&["note", "show", id, invalid_ag_marker, "--recorder-details"]);
    assert!(shown_invalid_marker.contains("  —\n"));
    assert!(!shown_invalid_marker.contains("ignored-root"));
    assert!(!shown_invalid_marker.contains("ignored-conv"));
    assert!(
        f.ok(&["note", "show", id, fallback_ag, "--recorder-details"])
            .contains(r#"  antigravity  data: {"session_id":"fallback-session"}"#)
    );
    assert!(
        f.ok(&["note", "show", id, empty_ag, "--recorder-details"])
            .contains("  antigravity  data: {}\n")
    );
}

#[test]
fn antigravity_session_is_recorded_and_prefers_root_conversation() {
    let f = Fixture::new();
    f.init();
    for (root, conv, expected, hidden) in [
        (
            Some("root-session"),
            "subagent-session",
            r#"antigravity  data: {"session_id":"root-session"}"#,
            Some("subagent-session"),
        ),
        (
            None,
            "direct-session",
            r#"antigravity  data: {"session_id":"direct-session"}"#,
            None,
        ),
    ] {
        let run = |args: &[&str]| {
            let mut command = f.command();
            command
                .env("ANTIGRAVITY_AGENT", "1")
                .env("ANTIGRAVITY_CONVERSATION_ID", conv);
            if let Some(root) = root {
                command.env("ANTIGRAVITY_ROOT_CONVERSATION_ID", root);
            }
            success(command.args(args).output().unwrap())
        };
        let actor = run(&["actor"]);
        assert_eq!(actor, format!("{expected}\n"));
        let created = run(&[
            "capture",
            "--label",
            "chore",
            "--accept",
            "--title",
            "antigravity provenance",
        ]);
        let id = created.split_whitespace().next().unwrap();
        run(&["start", id]);
        run(&["note", "add", id, "-m", "with antigravity session"]);
        let normal = f.ok(&["log", id]);
        assert!(normal.contains("antigravity"));
        assert!(!normal.contains("root-session"));
        assert!(!normal.contains(conv));
        let details = f.ok(&["log", id, "--recorder-details"]);
        assert_eq!(details.matches(expected).count(), 2);
        if let Some(hidden) = hidden {
            assert!(!details.contains(hidden));
        }
        let notes = f.ok(&["note", "list", id, "--recorder-details"]);
        assert!(notes.contains(expected));
        if let Some(hidden) = hidden {
            assert!(!notes.contains(hidden));
        }
    }
}

#[test]
fn claude_code_session_is_recorded_when_available() {
    let f = Fixture::new();
    f.init();
    let claude = |f: &Fixture| {
        let mut command = f.command();
        command.env("CLAUDECODE", "1");
        command
    };
    let created = success(
        claude(&f)
            .env("CLAUDE_CODE_SESSION_ID", "claude-session")
            .args([
                "capture",
                "--label",
                "chore",
                "--accept",
                "--title",
                "claude provenance",
            ])
            .output()
            .unwrap(),
    );
    let id = created.split_whitespace().next().unwrap();
    success(
        claude(&f)
            .env("CLAUDE_CODE_SESSION_ID", "claude-session")
            .args(["note", "add", id, "-m", "with session"])
            .output()
            .unwrap(),
    );
    success(claude(&f).args(["start", id]).output().unwrap());
    let normal = f.ok(&["log", id]);
    assert!(normal.contains("claude-code"));
    assert!(!normal.contains("claude-session"));
    let details = f.ok(&["log", id, "--recorder-details"]);
    assert_eq!(
        details
            .matches(r#"claude-code  data: {"session_id":"claude-session"}"#)
            .count(),
        1
    );
    assert_eq!(details.matches("claude-code  data: {}").count(), 1);
    assert!(
        f.ok(&["note", "list", id, "--recorder-details"])
            .contains(r#"claude-code  data: {"session_id":"claude-session"}"#)
    );
}

#[test]
fn recorder_details_preserve_unknown_json_and_escape_terminal_controls() {
    let f = Fixture::new();
    f.init();
    let id = f.accepted("unknown metadata");
    let mut store = f.store();
    store
        .update(|_, records, _| {
            let mut ctx = context();
            ctx.recorder = Some(Recorder {
                actor: "future\x1b[31m-agent".into(),
                data: BTreeMap::from([(
                    "nested".into(),
                    serde_json::json!({"number": 17, "array": [true, null], "text": "\x1b[31m"}),
                )]),
            });
            let note = records.add_note(&eid(&id), "unknown actor".into(), None, ctx)?;
            Ok((vec![Entry::Note(note)], ()))
        })
        .unwrap();
    let normal = f.ok(&["note", "list", &id]);
    assert!(!normal.contains('\x1b'));
    assert!(!normal.contains("nested"));
    let details = f.ok(&["note", "list", &id, "--recorder-details"]);
    assert!(!details.contains('\x1b'));
    assert!(details.contains(r#""array":[true,null]"#));
    assert!(details.contains(r#""number":17"#));
}

#[test]
fn recorder_help_is_available_without_a_store() {
    let f = Fixture::new();
    for args in [vec!["log", "--help"], vec!["note", "list", "--help"]] {
        assert!(f.ok(&args).contains("--recorder-details"));
    }
    assert!(f.ok(&["actor", "--help"]).contains("Antigravity"));
    assert!(!f.0.join(".axon").exists());
}

#[test]
fn actor_matches_the_recorder_details_of_records_made_in_the_same_environment() {
    let f = Fixture::new();
    f.init();
    for (session, expected) in [
        (
            Some("session-1"),
            r#"worker  data: {"session_id":"session-1"}"#,
        ),
        (None, "worker  data: {}"),
    ] {
        let run = |args: &[&str]| {
            let mut command = f.command();
            command.env("AXON_ACTOR", "worker");
            if let Some(session) = session {
                command.env("AXON_SESSION_ID", session);
            }
            success(command.args(args).output().unwrap())
        };
        let actor = run(&["actor"]);
        assert_eq!(actor, format!("{expected}\n"));
        let actor = actor.trim_end();
        let id = run(&["capture", "--label", "chore", "--title", "recorded"]);
        let id = id.split_whitespace().next().unwrap();
        let log = f.ok(&["log", id, "--recorder-details"]);
        let created = log.lines().next().unwrap();
        assert!(
            created.ends_with(&format!("  {actor}  Created: Undecided")),
            "{actor:?} in {created:?}"
        );
        let note = run(&["note", "add", id, "-m", "noted"]);
        let note = note.split_whitespace().nth(2).unwrap();
        for args in [
            vec!["note", "list", id, "--recorder-details"],
            vec!["note", "show", id, note, "--recorder-details"],
        ] {
            let shown = f.ok(&args);
            assert!(
                shown.contains(&format!("  {actor}\n")),
                "{actor:?} in {shown:?}"
            );
        }
    }
}

#[path = "lifecycle/file.rs"]
mod file_lifecycle;

#[path = "lifecycle/location.rs"]
mod location;

#[path = "lifecycle/workflow.rs"]
mod workflow;

#[path = "lifecycle/cli_properties.rs"]
mod cli_properties;
#[path = "lifecycle/contracts.rs"]
mod contracts;

#[path = "lifecycle/declaration.rs"]
mod declaration;

#[path = "lifecycle/approval.rs"]
mod approval;
