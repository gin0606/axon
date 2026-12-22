use super::display;
use axon::{
    Result,
    lifecycle::{EntityId, Kind, Label, Lifecycle},
    read,
};
use clap::{Args, Parser, Subcommand, ValueEnum, builder::PossibleValue};
use std::{io::Read, path::PathBuf, time::Duration};

#[derive(Parser)]
#[command(
    version,
    styles = display::cli_styles(),
    about = "A local issue tracker for Issues and Groups",
    after_help = "Use axon docs for the lifecycle and daily workflow. Group complete explicitly confirms that the outcomes of the Group and all its descendants have passed final review."
)]
pub(super) struct Cli {
    /// Disable ANSI decoration in all output, including help and diagnostics
    #[arg(long, global = true)]
    pub(super) no_color: bool,
    #[command(subcommand)]
    pub(super) command: Command,
}
#[derive(Subcommand)]
pub(super) enum Command {
    /// Explain the lifecycle, daily workflow and storage boundaries
    Docs {
        #[command(subcommand)]
        command: Option<Docs>,
    },
    /// Export Issues and complete Group subtrees as canonical declaration YAML
    #[command(
        after_help = "Example: axon export ID... > plan.yaml\nEdit title, description, label, parent or needs in plan.yaml.\nNext: axon import prepare plan.yaml\nFor a new plan: axon docs declaration --example > new-plan.yaml"
    )]
    Export {
        /// Issue or Group IDs; a Group is exported with all its descendants
        #[arg(required = true, num_args = 1.., value_name = "ID")]
        ids: Vec<String>,
    },
    /// Prepare, check and atomically apply declaration changes
    Import {
        #[command(subcommand)]
        command: Import,
    },
    /// Show the optional recorder (actor and data) detected in the current environment
    #[command(
        after_help = "The line is the recorder that records and Notes made here receive, in the same form as log, note list and note show with --recorder-details (actor  data: JSON), or — when no recorder is detected. Comparing it with axon log ID --recorder-details tells records made by another session apart. A session that only read an Entity leaves no record, so it cannot be seen this way. The session_id in the data is optional and may be missing; without it, another session with the same actor shows the same line.\n\nAXON_ACTOR, when set, is the actor ahead of any detection, and AXON_SESSION_ID, if also set, is saved as the session_id in the recorder data. Without AXON_ACTOR, Codex, Claude Code and Antigravity are detected from their own variables, then AI_AGENT, then USER. Empty or blank values count as unset. Only inherited environment variables are read, and the recorder grants no permission."
    )]
    Actor,
    /// Open the current management root in the Axon desktop app (macOS)
    #[command(
        after_help = "Gui finds the management root as other commands do and hands it to Axon.app through a me.gin0606.axon:// link: a running app takes it, otherwise macOS starts the app. Gui does not wait for the app; the app asks before registering a root it does not know, and reports a root it cannot open in its window.\nInstall Axon.app with brew install --cask gin0606/tap/axon-gui and open it once so that macOS knows it.\nThe store is not changed. Only on macOS."
    )]
    Gui,
    /// Write an unstyled shell completion script to stdout
    Completion {
        /// The shell to write the completion script for
        shell: clap_complete::Shell,
    },
    /// Check the store for corrupt files, conflicts, violations and missing records
    Storage {
        #[command(subcommand)]
        command: Storage,
    },
    /// Initialize a new management root
    #[command(
        after_help = "PREFIX uses ASCII lowercase letters, digits and hyphens, and starts and ends with a letter or digit.\nWithout PREFIX, init lowercases the management root directory name and fails if that is not a valid prefix.\nInit creates .axon/records/, .axon/header.json, .axon/.gitignore and an .axon/.gitattributes holding only \"* -text\", which stops Git line-ending conversion of record files; it sets no merge attributes. Inside Git it prints how to keep the store ignored or to track it; which one applies is your choice.\nInit does not create or edit the repository root's .gitignore, .gitattributes or Git config, and does not stage or commit any files."
    )]
    Init {
        /// ID prefix for generated Entity IDs
        prefix: Option<String>,
    },
    /// Register an Issue or Group; --accept registers it as adopted work
    Capture(Create),
    /// List saved Entities in creation order without running conditions
    List(ListOptions),
    /// List surfaced Undecided Entities with surfaced ancestors
    Proposals(CandidateOptions),
    /// List surfaced NotStarted Entities, InProgress Issues and the Groups above them, including blocked work
    Tasks(CandidateOptions),
    /// Set, repair or approve resurfacing conditions without running them
    Condition {
        #[command(subcommand)]
        command: Condition,
    },
    /// Show text, the situation from evaluated conditions, unmet prerequisites and all Group descendants
    #[command(
        after_help = "Like tasks, show runs the resurfacing conditions that decide the situation of a NotStarted Entity: the ancestors, the Entity itself and, for a Group, its startable descendants. Undecided, InProgress and terminal Entities run nothing. An unsurfaced Issue is shown as Unsurfaced, and a stalled Group lists unsurfaced candidates, its own unsatisfied condition and an unsurfaced ancestor under Stalled.
Conditions run through /bin/sh -c: exit 0 is satisfied, 1 is unsatisfied, other exits fail the whole command.
Only commands approved on this machine run. An unapproved condition is not run, counts as satisfied and adds +Unapproved to its Entity's situation; stderr gives the count. Review them with condition unapproved and approve one with condition allow ID --digest DIGEST.
To read saved information without running any condition, add --skip-conditions; the situation is then derived as if every condition were satisfied."
    )]
    Show {
        #[arg(help = ENTITY_ID_HELP)]
        id: String,
        /// Include saved lifecycle, condition and all direct relationships without duplicate wait sections; a command condition also shows its approval, digest and escaped command (decide approvals from condition unapproved instead: the description can hold lines of the same form)
        #[arg(long)]
        details: bool,
        /// Run no condition and derive the situation as if every condition were satisfied
        #[arg(long, conflicts_with = "trace_conditions")]
        skip_conditions: bool,
        #[command(flatten)]
        conditions: ConditionOptions,
    },
    /// Append or read immutable Notes
    Note {
        #[command(subcommand)]
        command: Notes,
    },
    /// Read the records of an Entity: state changes, edits, relationships, conversions and resolutions
    #[command(
        after_help = "Includes saved reasons for every displayed record kind, including creation and import, but excludes Notes. Title and description edits show which fields changed, not the before/after text."
    )]
    Log {
        #[arg(help = ENTITY_ID_HELP)]
        id: String,
        /// Include the stored recorder data as JSON
        #[arg(long)]
        recorder_details: bool,
    },
    /// Adopt an Undecided Entity
    Accept(Change),
    /// Withdraw adoption of a NotStarted Entity
    Withdraw(Change),
    /// Start an Issue after checking ancestor adoption and dependency prerequisites
    Start(Change),
    /// Release an InProgress Issue back to NotStarted
    Release(Change),
    /// Complete work; for a Group, explicitly confirm final review of its overall outcomes
    Complete(Change),
    /// Cancel work
    Cancel(Change),
    /// Return a Cancelled Entity to Undecided
    Reconsider(Change),
    /// Return a Completed Entity to NotStarted; rejected while Completed dependents remain
    Reopen(Change),
    /// Convert an unstarted Entity between Issue and Group without changing anything else
    #[command(
        after_help = "Example: axon convert ID --kind group\nOnly an Undecided or NotStarted Entity converts; release an InProgress Issue first, and a Group with children is not converted to an Issue. Lifecycle, parent, dependencies, text, label, condition and Notes stay as they are. Converting to the kind the Entity already has is No changes.\nA Group's description states its overall outcomes and what its final review confirms, so reread an Issue's description after converting it."
    )]
    Convert {
        #[arg(help = ENTITY_ID_HELP)]
        id: String,
        /// The kind to convert to
        #[arg(long, value_enum)]
        kind: EntityKind,
        #[arg(short, long, help = REASON_HELP)]
        reason: Option<String>,
    },
    /// List conflicted Entities with their heads, or resolve one by taking a head's value
    #[command(
        after_help = "Example: axon resolve\n         axon resolve ID --head RECORD_ID -r 'keep the side with remaining work'\nWithout ID every conflicted Entity is listed; with ID alone, that Entity. Each head line has the record ID, time, actor, record kind, and the lifecycle, kind, label and title of that head. When the Entity has a gap, a head whose own parent record is missing, or from which following parent records never reaches the oldest record of the Entity (its creation, or else the earliest record whose parents are all missing), is marked \"parent missing; likely newer\": a cherry-pick or revert left a gap, and that head is probably the later record.\nWith ID and --head RECORD_ID (a complete record ID from the listing) a resolve record takes that head's value and joins every head; the Entity is settled at once. Violations that remain are shown by axon show and axon storage check and repaired with ordinary commands."
    )]
    Resolve {
        /// The conflicted Entity; without it every conflicted Entity is listed
        id: Option<String>,
        /// The complete record ID of the head whose value the Entity takes
        #[arg(long, value_name = "RECORD_ID", requires = "id")]
        head: Option<String>,
        #[arg(short, long, requires = "head", help = REASON_HELP)]
        reason: Option<String>,
    },
    /// Change the label that classifies the kind of work, without changing lifecycle
    #[command(after_help = LABEL_HELP)]
    Label {
        #[command(subcommand)]
        command: LabelCommand,
    },
    /// Edit title or description without changing lifecycle
    Write {
        #[arg(help = ENTITY_ID_HELP)]
        id: String,
        /// New title: one line, at most 200 characters
        #[arg(long)]
        title: Option<String>,
        #[command(flatten)]
        body: Body,
        #[arg(short, long, help = REASON_HELP)]
        reason: Option<String>,
    },
    /// Add or remove explicit dependencies
    Dep {
        #[command(subcommand)]
        command: Dependency,
    },
    /// Set or unset the parent Group without changing lifecycle
    Parent {
        #[command(subcommand)]
        command: Parent,
    },
}
#[derive(Subcommand)]
pub(super) enum Import {
    /// Assign new IDs and atomically rewrite FILE as canonical YAML; storage is unchanged
    #[command(
        after_help = "Example: axon import prepare plan.yaml\nPrints new key -> full ID mappings. Storage is unchanged.\nAn assigned new ID with a different stored value is a conflict. Export that ID into a separate file and transfer your edits; to intentionally create a new Entity, set id: null.\nNext: axon import check plan.yaml"
    )]
    Prepare {
        /// Declaration YAML file; rewritten in place as canonical YAML with new IDs assigned
        file: PathBuf,
    },
    /// Validate canonical FILE and display changes without writing or running conditions
    #[command(
        after_help = "Example: axon import check plan.yaml\nReview each Entity's creation or its title, description, label, parent and needs changes.\nNext, after reviewing: axon import apply plan.yaml"
    )]
    Check {
        /// Declaration YAML file prepared by axon import prepare
        file: PathBuf,
    },
    /// Apply all changes atomically and refresh FILE; safe to retry the same declaration
    #[command(
        after_help = "Example: axon import apply plan.yaml\nSaves all changes and refreshes the declaration. Prints key -> full ID mappings for records that had base: null.\nExit status 0 and the success output confirm the apply; no follow-up check is required."
    )]
    Apply {
        /// Declaration YAML file to apply; refreshed after applying
        file: PathBuf,
    },
}
#[derive(Subcommand)]
pub(super) enum Docs {
    /// Explain declaration fields and the prepare/check/apply workflow
    Declaration {
        /// Print only a canonical YAML template for a new plan
        #[arg(long)]
        example: bool,
    },
}
#[derive(Subcommand)]
pub(super) enum Storage {
    /// Report corrupt files, conflicted Entities, structural violations and missing parent records
    #[command(
        after_help = "Without ROOT the store found by discovery is checked; with ROOT that management root is checked without discovery, but Git is consulted as discovery does: inside a Git worktree an unmerged index under .axon/ is an error naming the unmerged paths and that worktree, reported alone before the header or any damage is looked at, and a Git repository that discovery rejects is an error too.\nA header in a newer format than this axon reads is an error of its own, not counted as corruption: update axon to read that store.\nCorrupt files, conflicts, violations and a newer format exit 1; missing parent records (gaps) are reported as information and exit 0.\nNo condition runs and nothing is written."
    )]
    Check {
        /// The management root holding .axon/ to check instead of the discovered store
        root: Option<PathBuf>,
    },
}
#[derive(Args)]
#[command(
    after_help = "Conditions run through /bin/sh -c: exit 0 is satisfied, 1 is unsatisfied, other exits fail the whole list.
Only commands approved on this machine run: condition set and capture --command approve the command they are given. An unapproved condition is not run, counts as satisfied and adds +Unapproved to its Entity's situation; stderr gives the count. Review them with condition unapproved and approve one with condition allow ID --digest DIGEST.
The working directory is the current Git worktree root, or the management root outside Git.
Ctrl-C and timeout send TERM to the process group, then KILL after 1s.
Each stdout/stderr stream retains up to 64 KiB (first and last 32 KiB on overflow).
Examples: axon tasks --condition-timeout 500ms; axon proposals --trace-conditions
Absence from a candidate list does not mean an Entity is missing. Use list for the complete inventory."
)]
pub(super) struct CandidateOptions {
    #[command(flatten)]
    pub(super) selection: Selection,
    #[command(flatten)]
    pub(super) conditions: ConditionOptions,
}
/// How one command runs the conditions it evaluates.
#[derive(Args)]
pub(super) struct ConditionOptions {
    /// Per-command timeout: positive integer followed by ms, s, m or h
    #[arg(long, default_value = "30s", value_parser = parse_timeout)]
    pub(super) condition_timeout: Duration,
    /// Write evaluated condition results and captured output to stderr
    #[arg(long)]
    pub(super) trace_conditions: bool,
}
#[derive(Subcommand)]
pub(super) enum Condition {
    /// Save or replace a shell condition without evaluating it
    #[command(
        after_help = "Example: axon condition set ID --command 'test -f ready.txt'\nExit 0=satisfied, 1=unsatisfied, others=evaluation failed. Repair broken conditions with set or unset.\nThe command is approved to run on this machine, also when it is already stored; set it only when you wrote or checked it."
    )]
    Set {
        #[arg(help = ENTITY_ID_HELP)]
        id: String,
        /// Shell command to store and approve on this machine; it runs only when conditions are evaluated
        #[arg(long)]
        command: String,
        #[arg(short, long, help = REASON_HELP)]
        reason: Option<String>,
    },
    /// Remove the condition without changing lifecycle
    Unset {
        #[arg(help = ENTITY_ID_HELP)]
        id: String,
        #[arg(short, long, help = REASON_HELP)]
        reason: Option<String>,
    },
    /// List Entities whose condition is not approved on this machine, without running any
    #[command(
        after_help = "Each Entity is shown as in list, followed by the Digest and the Command, escaped so that it maps back to exactly one string. Read the command here, not in show --details, whose description can hold lines of the same form, before approving it with condition allow ID --digest DIGEST.\nAn unapproved condition is not run by proposals, tasks or show; it counts as satisfied and marks its Entity +Unapproved."
    )]
    Unapproved,
    /// Approve the current condition of an Entity to run on this machine
    #[command(
        after_help = "Example: axon condition allow ID --digest DIGEST\nTake the DIGEST from condition unapproved, or from this command's refusal of a mismatched digest, after reading the Command (not from show --details, whose description can hold lines of the same form): the approval is refused if the condition has changed since. Without --digest the condition as it is now is approved, unread.\nThe approval is not a record: it has no reason and does not appear in log. It covers the same command on every Entity, in this clone (inside Git) or this management root (outside Git).\nNo command revokes an approval: delete the digest's line from the approvals file (axon-condition-approvals in the common Git directory, or a file under axon-condition-approvals in the state directory outside Git), or delete the file to discard every approval."
    )]
    Allow {
        /// The complete Entity ID; its random part is not resolved
        id: String,
        /// The digest of the command you checked: 64 lowercase hexadecimal characters
        #[arg(long, value_parser = parse_digest)]
        digest: Option<String>,
    },
}
#[derive(Args)]
pub(super) struct Body {
    /// Description text given inline; -F reads it from a file or standard input
    #[arg(short = 'm', long, conflicts_with = "description_file")]
    pub(super) description: Option<String>,
    /// Read UTF-8 text from a file; - reads standard input
    #[arg(short = 'F', long = "file")]
    pub(super) description_file: Option<PathBuf>,
}
impl Body {
    pub(super) fn read(self) -> Result<Option<String>> {
        match self.description_file {
            Some(path) if path.as_os_str() == "-" => {
                let mut text = String::new();
                std::io::stdin().read_to_string(&mut text)?;
                Ok(Some(text))
            }
            Some(path) => Ok(Some(std::fs::read_to_string(&path).map_err(|e| {
                axon::Error::Invalid(format!("cannot read text file {}: {e}", path.display()))
            })?)),
            None => Ok(self.description),
        }
    }
}
#[derive(Args)]
#[command(after_help = LABEL_HELP)]
pub(super) struct Create {
    /// Title of the new Entity: one line, at most 200 characters
    #[arg(long)]
    pub(super) title: String,
    /// Entity kind to create
    #[arg(long, value_enum, default_value = "issue")]
    pub(super) kind: EntityKind,
    /// The kind of work: required, one of the fixed set
    #[arg(long, value_enum)]
    pub(super) label: LabelValue,
    /// Register as adopted work in NotStarted instead of Undecided
    #[arg(long)]
    pub(super) accept: bool,
    /// Initial shell condition; stored without evaluation and approved on this machine
    #[arg(long)]
    pub(super) command: Option<String>,
    #[command(flatten)]
    pub(super) body: Body,
    /// ID of the containing Group; an Issue starts only after every ancestor Group is adopted
    #[arg(long)]
    pub(super) parent: Option<String>,
    /// ID of a dependency that must be Completed first; repeat for several
    #[arg(long)]
    pub(super) needs: Vec<String>,
}
#[derive(Args)]
pub(super) struct Change {
    #[arg(help = ENTITY_ID_HELP)]
    pub(super) id: String,
    #[arg(short, long, help = REASON_HELP)]
    pub(super) reason: Option<String>,
}
const REASON_HELP: &str = "Optional decision reason saved with the operation: one nonblank line of at most 500 characters, without control characters. See axon docs for when it is saved and how it differs from descriptions and Notes.";
/// The help for a positional Entity ID that has no more specific role.
const ENTITY_ID_HELP: &str =
    "Entity ID: the complete ID, or its whole random part (what follows the last hyphen)";
/// The label help shared by the commands that take one.
const LABEL_HELP: &str = "Every Entity has exactly one label from a fixed set: bug, feat, chore, docs, test, refactor, spike.
A label classifies the kind of work; it is not a priority and changes no lifecycle rule, candidate list or situation. A Group's label is the main kind of work across the Group.
There is no unset, and the label of a Completed or Cancelled Entity cannot be changed.";
#[derive(Subcommand)]
pub(super) enum LabelCommand {
    /// Replace the label; the same value is No changes
    #[command(after_help = LABEL_HELP)]
    Set {
        #[arg(help = ENTITY_ID_HELP)]
        id: String,
        /// The new label
        #[arg(value_enum)]
        value: LabelValue,
        #[arg(short, long, help = REASON_HELP)]
        reason: Option<String>,
    },
}
/// A label given on the command line, spelled as the common core spells it.
#[derive(Clone, Copy)]
pub struct LabelValue(pub Label);
impl ValueEnum for LabelValue {
    fn value_variants<'a>() -> &'a [Self] {
        const VALUES: [LabelValue; Label::ALL.len()] = {
            let mut values = [LabelValue(Label::ALL[0]); Label::ALL.len()];
            let mut index = 0;
            while index < values.len() {
                values[index] = LabelValue(Label::ALL[index]);
                index += 1;
            }
            values
        };
        &VALUES
    }
    fn to_possible_value(&self) -> Option<PossibleValue> {
        Some(PossibleValue::new(self.0.name()).help(match self.0 {
            Label::Bug => "Fix behavior that differs from what is expected",
            Label::Feat => "Add new behavior or a feature",
            Label::Chore => "Maintenance that changes no behavior: dependencies, CI, settings",
            Label::Docs => "Documents, help or skills",
            Label::Test => "Add or reorganize tests",
            Label::Refactor => "Reorganize structure without changing behavior",
            Label::Spike => "Investigate in order to decide: open questions, specifications, plans",
        }))
    }
}
#[derive(Subcommand)]
pub(super) enum Parent {
    /// Set or move the parent Group
    Set {
        #[arg(help = ENTITY_ID_HELP)]
        id: String,
        /// ID of the parent Group
        #[arg(long)]
        parent: String,
        #[arg(short, long, help = REASON_HELP)]
        reason: Option<String>,
    },
    /// Remove the parent Group
    Unset {
        #[arg(help = ENTITY_ID_HELP)]
        id: String,
        #[arg(short, long, help = REASON_HELP)]
        reason: Option<String>,
    },
}
#[derive(Subcommand)]
pub(super) enum Dependency {
    /// Make ID wait until the --needs Entity is Completed; a Group's dependency also holds the start of every Issue below it
    #[command(after_help = "Example: axon dep add A --needs B\nA waits until B is Completed.")]
    Add {
        /// ID of the Entity that waits
        id: String,
        /// ID of the Entity that must be Completed first
        #[arg(long)]
        needs: String,
        #[arg(short, long, help = REASON_HELP)]
        reason: Option<String>,
    },
    /// Remove the dependency of ID on the --needs Entity
    Rm {
        /// ID of the Entity that waits
        id: String,
        /// ID of the Entity it no longer waits for
        #[arg(long)]
        needs: String,
        #[arg(short, long, help = REASON_HELP)]
        reason: Option<String>,
    },
}
#[derive(Subcommand)]
pub(super) enum Notes {
    /// Search all Note bodies, including terminal Entities, without running conditions
    #[command(
        after_help = "Matches case-sensitive literal text without trimming or Unicode normalization. Prints one line per Note: complete Entity and Note IDs, local timestamp and an escaped excerpt around the first match. Entities are listed in creation order and Notes in time order (record ID order at the same time). Read the original with axon note show ID NOTE_ID. No matches succeeds with empty stdout. For a query beginning with a hyphen use: axon note search -- '--text'."
    )]
    Search {
        /// Literal text to find in Note bodies
        #[arg(value_parser = clap::builder::NonEmptyStringValueParser::new())]
        query: String,
    },
    /// Read one Note by its complete stable ID
    Show {
        /// ID of the Entity the Note belongs to: the complete ID, or its whole random part (what
        /// follows the last hyphen)
        id: String,
        /// The complete Note ID, as printed by note add, note list and note search
        note_id: String,
        /// Include the stored recorder data as JSON
        #[arg(long)]
        recorder_details: bool,
    },
    /// Read every Note of an Entity in time order
    List {
        #[arg(help = ENTITY_ID_HELP)]
        id: String,
        /// Include the stored recorder data as JSON
        #[arg(long)]
        recorder_details: bool,
    },
    /// Append an immutable Note to an Entity
    #[command(
        after_help = "Example: axon note add ID -F result.md\n         axon note add ID -F - < result.md"
    )]
    Add {
        #[arg(help = ENTITY_ID_HELP)]
        id: String,
        /// Note text given inline
        #[arg(
            short = 'm',
            long,
            required_unless_present = "file",
            conflicts_with = "file"
        )]
        message: Option<String>,
        /// Read UTF-8 Note text from a file; - reads standard input
        #[arg(short = 'F', long)]
        file: Option<PathBuf>,
    },
}
#[derive(Clone, Copy, ValueEnum)]
pub enum EntityKind {
    Issue,
    Group,
}
impl EntityKind {
    pub fn kind(self) -> Kind {
        match self {
            Self::Issue => Kind::Issue,
            Self::Group => Kind::Group,
        }
    }
    fn matches(self, kind: Kind) -> bool {
        self.kind() == kind
    }
}
#[derive(Clone, Copy, ValueEnum)]
pub enum LifecycleFilter {
    Undecided,
    NotStarted,
    InProgress,
    Completed,
    Cancelled,
}
impl LifecycleFilter {
    fn state(self) -> Lifecycle {
        match self {
            Self::Undecided => Lifecycle::Undecided,
            Self::NotStarted => Lifecycle::NotStarted,
            Self::InProgress => Lifecycle::InProgress,
            Self::Completed => Lifecycle::Completed,
            Self::Cancelled => Lifecycle::Cancelled,
        }
    }
}
#[derive(Args)]
pub struct Selection {
    /// Restrict the Entity kind before evaluating any conditions
    #[arg(long)]
    pub(super) kind: Option<EntityKind>,
    /// Restrict the label before evaluating any conditions; AND with other filters
    #[arg(long, value_enum)]
    pub(super) label: Option<LabelValue>,
    /// Literal, case-sensitive text in current title or description; AND with other filters. Search Note bodies with axon note search
    #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
    pub search: Option<String>,
}
impl Selection {
    /// Whether the Entity's presented value (its current value, or its first head's while
    /// conflicted) matches the kind, label and search filters.
    pub fn matches(&self, view: &read::View<'_>, id: &EntityId) -> bool {
        let Some(current) = view.presented(id) else {
            return false;
        };
        self.kind.is_none_or(|k| k.matches(current.kind))
            && self.label.is_none_or(|l| l.0 == current.label)
            && self
                .search
                .as_ref()
                .is_none_or(|query| !read::matches_in(current, query).is_empty())
    }
}
#[derive(Args)]
pub struct ListOptions {
    #[command(flatten)]
    pub selection: Selection,
    /// Restrict the lifecycle; a Group matches by its effective value (independent of surfacing and blocking)
    #[arg(long)]
    pub(super) lifecycle: Option<LifecycleFilter>,
    /// Select terminal (true) or non-terminal (false) Entities; omit for both
    #[arg(long, action = clap::ArgAction::Set)]
    pub(super) terminal: Option<bool>,
}
impl ListOptions {
    /// A conflicted Entity has no lifecycle, so a lifecycle or terminal filter leaves it out.
    pub fn matches(&self, view: &read::View<'_>, id: &EntityId) -> bool {
        self.selection.matches(view, id)
            && self
                .lifecycle
                .is_none_or(|l| view.effective(id) == Some(l.state()))
            && self.terminal.is_none_or(|terminal| {
                view.current(id)
                    .is_some_and(|c| terminal != c.lifecycle.editable())
            })
    }
}
pub fn parse_digest(value: &str) -> std::result::Result<String, String> {
    if axon::approval::is_digest(value) {
        Ok(value.to_owned())
    } else {
        Err("expected 64 lowercase hexadecimal characters".into())
    }
}
pub fn parse_timeout(value: &str) -> std::result::Result<Duration, String> {
    let (number, factor) = if let Some(n) = value.strip_suffix("ms") {
        (n, 1_u64)
    } else if let Some(n) = value.strip_suffix('s') {
        (n, 1_000)
    } else if let Some(n) = value.strip_suffix('m') {
        (n, 60_000)
    } else if let Some(n) = value.strip_suffix('h') {
        (n, 3_600_000)
    } else {
        return Err(
            "use a positive integer followed by ms, s, m or h (for example 500ms or 2m)".into(),
        );
    };
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return Err("timeout requires a positive integer".into());
    }
    let milliseconds = number
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(factor))
        .filter(|n| *n > 0)
        .ok_or("timeout must be positive and fit in milliseconds")?;
    Ok(Duration::from_millis(milliseconds))
}
pub fn operation_label(command: &Command) -> String {
    let (operation, target): (&str, Option<&str>) = match command {
        Command::Show { id, .. } => ("show", Some(id)),
        Command::Write { id, .. } => ("write", Some(id)),
        Command::Log { id, .. } => ("log", Some(id)),
        Command::Accept(c) => ("accept", Some(&c.id)),
        Command::Withdraw(c) => ("withdraw", Some(&c.id)),
        Command::Start(c) => ("start", Some(&c.id)),
        Command::Release(c) => ("release", Some(&c.id)),
        Command::Complete(c) => ("complete", Some(&c.id)),
        Command::Cancel(c) => ("cancel", Some(&c.id)),
        Command::Reconsider(c) => ("reconsider", Some(&c.id)),
        Command::Reopen(c) => ("reopen", Some(&c.id)),
        Command::Convert { id, .. } => ("convert", Some(id)),
        Command::Label {
            command: LabelCommand::Set { id, .. },
        } => ("label set", Some(id)),
        Command::Resolve { id, .. } => ("resolve", id.as_deref()),
        Command::Condition {
            command: Condition::Set { id, .. },
        } => ("condition set", Some(id)),
        Command::Condition {
            command: Condition::Unset { id, .. },
        } => ("condition unset", Some(id)),
        Command::Condition {
            command: Condition::Allow { id, .. },
        } => ("condition allow", Some(id)),
        Command::Condition {
            command: Condition::Unapproved,
        } => ("condition unapproved", None),
        Command::Dep {
            command: Dependency::Add { id, .. },
        } => ("dep add", Some(id)),
        Command::Dep {
            command: Dependency::Rm { id, .. },
        } => ("dep rm", Some(id)),
        Command::Parent {
            command: Parent::Set { id, .. },
        } => ("parent set", Some(id)),
        Command::Parent {
            command: Parent::Unset { id, .. },
        } => ("parent unset", Some(id)),
        Command::Note {
            command: Notes::Add { id, .. },
        } => ("note add", Some(id)),
        Command::Note {
            command: Notes::List { id, .. },
        } => ("note list", Some(id)),
        Command::Note {
            command: Notes::Show { id, .. },
        } => ("note show", Some(id)),
        Command::Capture(_) => ("capture", None),
        Command::List(_) => ("list", None),
        Command::Tasks(_) => ("tasks", None),
        Command::Proposals(_) => ("proposals", None),
        Command::Init { .. } => ("init", None),
        Command::Storage { .. } => ("storage check", None),
        Command::Docs { .. } => ("docs", None),
        Command::Import { .. } => ("import", None),
        Command::Export { .. } => ("export", None),
        Command::Actor => ("actor", None),
        Command::Gui => ("gui", None),
        Command::Note {
            command: Notes::Search { .. },
        } => ("note search", None),
        Command::Completion { .. } => ("completion", None),
    };
    target
        .map(|t| format!("{t} {operation}"))
        .unwrap_or_else(|| operation.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_condition_evaluating_command_defaults_to_a_thirty_second_timeout() {
        for args in [
            ["axon", "tasks"].as_slice(),
            &["axon", "proposals"],
            &["axon", "show", "ID"],
        ] {
            let conditions = match Cli::try_parse_from(args).unwrap().command {
                Command::Tasks(options) | Command::Proposals(options) => options.conditions,
                Command::Show { conditions, .. } => conditions,
                _ => unreachable!(),
            };
            assert_eq!(conditions.condition_timeout, Duration::from_secs(30));
        }
    }

    #[test]
    fn every_subcommand_and_argument_has_a_description() {
        fn check(command: &clap::Command, path: &str, missing: &mut Vec<String>) {
            for arg in command.get_arguments() {
                let id = arg.get_id().as_str();
                if matches!(id, "help" | "version") {
                    continue;
                }
                if arg
                    .get_help()
                    .is_none_or(|h| h.to_string().trim().is_empty())
                {
                    missing.push(format!("{path} {id}"));
                }
            }
            for child in command.get_subcommands() {
                if child.get_name() == "help" {
                    continue;
                }
                let child_path = format!("{path} {}", child.get_name());
                if child
                    .get_about()
                    .is_none_or(|a| a.to_string().trim().is_empty())
                {
                    missing.push(child_path.clone());
                }
                check(child, &child_path, missing);
            }
        }
        let mut command = <Cli as clap::CommandFactory>::command();
        command.build();
        let mut missing = Vec::new();
        check(&command, "axon", &mut missing);
        assert!(missing.is_empty(), "missing descriptions: {missing:#?}");
    }
}
