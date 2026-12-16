use super::{
    Output, Publication,
    args::{Body, Change, Condition, Create, Dependency, Import, LabelCommand, Parent},
    display, output,
    render::{
        command_lines, confirmation, converted, declaration_changes, declaration_ids,
        plain_command_lines, situation_label,
    },
    store::{context, fresh_entity_id, open, random_part, resolve},
};
use axon::{
    Result,
    approval::{self, Added, WriteError},
    lifecycle::{
        Context, EntityId, Kind, Lifecycle, Operation, StoreId,
        record::{Current, Entry, Record, RecordId, Store, View},
    },
    location::Location,
};
use chrono::Utc;
use std::{cell::RefCell, collections::BTreeSet, path::PathBuf};

/// A publication whose result is unknown may have saved a condition, but never its approval:
/// approvals are written only after a record is known to be published.
fn approval_after_unknown(
    error: axon::Error,
    id: &RefCell<Option<EntityId>>,
    command: &str,
) -> axon::Error {
    match (error, id.borrow().as_ref()) {
        (axon::Error::PublicationUnknown(message), Some(id)) => {
            axon::Error::PublicationUnknown(format!(
                "{message}; even if the record was published, the condition is not approved; approve it with axon condition allow {id} --digest {}",
                approval::digest(command)
            ))
        }
        (error, _) => error,
    }
}
/// Approves the command of a record just published. The record stays applied whatever
/// happens here, so a failure is a warning after the success output, never an error.
fn approve_published(location: &Location, store: &StoreId, id: &EntityId, command: &str) -> String {
    let digest = approval::digest(command);
    match approval::approve(location, store, &digest) {
        Ok(_) => String::new(),
        Err(WriteError::NotApplied(problem)) => format!(
            "{} approval not saved ({}); the condition is saved but will not run until approved; after fixing that, approve it with axon condition allow {id} --digest {digest}\n",
            display::warning_label(),
            display::line(problem.detail())
        ),
        Err(WriteError::Unknown(problem)) => format!(
            "{} approval result unknown ({}); check whether {id} is listed by axon condition unapproved\n",
            display::warning_label(),
            display::line(problem.detail())
        ),
    }
}

/// One ordinary mutation: resolve against the locked record set, produce at most one record,
/// publish it and confirm from the result.
fn mutate(
    reason_supplied: bool,
    change: impl FnOnce(&Store, &View) -> Result<(Option<Record>, String)>,
) -> Result<Output> {
    let (_, mut store) = open()?;
    let (text, saved) = store.update(|_, records, view| {
        let (record, mut text) = change(records, view)?;
        if record.is_none() && reason_supplied {
            text = format!(
                "{}  Reason not saved; use axon note add to record it.\n",
                text.trim_end()
            );
        }
        let saved = record.is_some();
        Ok((
            record.into_iter().map(Entry::Record).collect(),
            (text, saved),
        ))
    })?;
    Ok(output(text, saved))
}

pub(super) fn import(command: Import) -> Result<Output> {
    let (_, mut store) = open()?;
    match command {
        Import::Apply { file } => {
            let outcome = axon::declaration_file::apply(&mut store, &file, context())?;
            Ok(Output {
                text: display::human_text(format!(
                    "Applied: {}; declaration updated: {}\n{}",
                    if outcome.changed {
                        "storage applied"
                    } else {
                        "storage unchanged (no-op)"
                    },
                    display::line(file.display()),
                    declaration_ids(&outcome.new_ids)
                )),
                publication: if outcome.changed {
                    Publication::StorageAndDeclaration
                } else {
                    Publication::Declaration
                },
                diagnostic: String::new(),
                trailer: String::new(),
                failed: false,
            })
        }
        command => {
            let (header, records, view) = store.read()?;
            let file = match &command {
                Import::Prepare { file } | Import::Check { file } => file,
                Import::Apply { .. } => unreachable!(),
            };
            let bytes = std::fs::read(file)?;
            let input = std::str::from_utf8(&bytes)
                .map_err(|e| axon::Error::Invalid(format!("Declaration schema: {e}")))?;
            let mut declaration = axon::declaration::parse_unvalidated(input)
                .map_err(|e| axon::Error::Invalid(e.to_string()))?;
            let publication = if matches!(&command, Import::Prepare { .. }) {
                Publication::Declaration
            } else {
                Publication::None
            };
            let text = match command {
                Import::Apply { .. } => unreachable!(),
                Import::Prepare { ref file } => {
                    declaration
                        .prepare(&records, &header.prefix)
                        .map_err(|e| axon::Error::Invalid(e.to_string()))?;
                    let text = declaration
                        .serialize(&view)
                        .map_err(|e| axon::Error::Invalid(e.to_string()))?;
                    axon::declaration_file::rewrite(file, &bytes, text.as_bytes())?;
                    format!(
                        "Prepared {}. Storage unchanged.\n{}",
                        display::line(file.display()),
                        declaration_ids(&declaration.assigned_new_ids())
                    )
                }
                Import::Check { .. } => {
                    let checked = declaration
                        .check(
                            input,
                            &records,
                            Context {
                                at: Utc::now(),
                                recorder: None,
                            },
                        )
                        .map_err(|e| axon::Error::Invalid(e.to_string()))?;
                    declaration_changes(&declaration, &view, &checked)?
                }
            };
            Ok(Output {
                text: display::human_text(text),
                publication,
                diagnostic: String::new(),
                trailer: String::new(),
                failed: false,
            })
        }
    }
}
pub(super) fn capture(args: Create) -> Result<Output> {
    let kind = args.kind.kind();
    let lifecycle = if args.accept {
        Lifecycle::NotStarted
    } else {
        Lifecycle::Undecided
    };
    let description = args.body.read()?.unwrap_or_default();
    let title = args.title;
    let command = args.command.clone();
    let (location, mut store) = open()?;
    let created = RefCell::new(None);
    let (text, store_id) = store
        .update(|header, records, view| {
            let parent = args.parent.map(|p| resolve(view, &p)).transpose()?;
            let needs = args
                .needs
                .into_iter()
                .map(|p| resolve(view, &p))
                .collect::<Result<BTreeSet<_>>>()?;
            let id = fresh_entity_id(&header.prefix, view)?;
            *created.borrow_mut() = Some(id.clone());
            let record = records.create(
                id.clone(),
                Current {
                    kind,
                    lifecycle,
                    owner: None,
                    title,
                    description,
                    label: args.label.0,
                    condition: args.command,
                    parent,
                    needs,
                },
                context(),
            )?;
            let title = display::line(&record.after.title);
            let text = format!(
                "{}  {}  {}  {}  {title}\n",
                display::identity(&id),
                display::positive("Created"),
                display::muted(format!("{kind:?}")),
                display::situation(&format!("{lifecycle:?}"))
            );
            Ok((vec![Entry::Record(record)], (text, header.store.clone())))
        })
        .map_err(|error| match &command {
            Some(command) => approval_after_unknown(error, &created, command),
            None => error,
        })?;
    let mut out = output(text, true);
    if let (Some(command), Some(id)) = (&command, created.borrow().as_ref()) {
        out.trailer = approve_published(&location, &store_id, id, command);
    }
    Ok(out)
}

pub(super) fn write(
    value: String,
    title: Option<String>,
    body: Body,
    reason: Option<String>,
) -> Result<Output> {
    let body = body.read()?;
    if title.is_none() && body.is_none() {
        return Err(axon::Error::Invalid(
            "write requires --title, --description or --file".into(),
        ));
    }
    mutate(reason.is_some(), |records, view| {
        let id = resolve(view, &value)?;
        let record = records.write(&id, title, body, reason, context())?;
        let mut changes = Vec::new();
        if let Some(record) = &record {
            let before = view.current(&id).expect("settled Entity");
            let after = &record.after;
            if before.title != after.title {
                changes.push("Title updated");
            }
            if before.description != after.description {
                changes.push(if after.description.is_empty() {
                    "Description removed"
                } else {
                    "Description updated"
                });
            }
        }
        if changes.is_empty() {
            changes.push("No changes");
        }
        Ok((record, confirmation(&id, &changes.join("  "))))
    })
}
pub(super) fn label(command: LabelCommand) -> Result<Output> {
    let LabelCommand::Set {
        id: value,
        value: label,
        reason,
    } = command;
    mutate(reason.is_some(), |records, view| {
        let id = resolve(view, &value)?;
        let record = records.set_label(&id, label.0, reason, context())?;
        let text = confirmation(
            &id,
            &format!(
                "{}: {}",
                if record.is_none() {
                    "No changes  Label"
                } else {
                    "Label updated"
                },
                label.0
            ),
        );
        Ok((record, text))
    })
}
pub(super) fn add_note(
    value: String,
    message: Option<String>,
    file: Option<PathBuf>,
) -> Result<Output> {
    let body = Body {
        description: message,
        description_file: file,
    }
    .read()?
    .unwrap_or_default();
    let (_, mut store) = open()?;
    let text = store.update(|_, records, view| {
        let id = resolve(view, &value)?;
        let note = records.add_note(&id, body, None, context())?;
        let entry = Entry::Note(note);
        let note_id = entry.id()?;
        Ok((
            vec![entry],
            confirmation(&id, &format!("Note {note_id} recorded")),
        ))
    })?;
    Ok(output(text, true))
}
pub(super) fn parent(command: Parent) -> Result<Output> {
    let (value, parent, reason) = match command {
        Parent::Set { id, parent, reason } => (id, Some(parent), reason),
        Parent::Unset { id, reason } => (id, None, reason),
    };
    mutate(reason.is_some(), |records, view| {
        let id = resolve(view, &value)?;
        let parent = parent.map(|p| resolve(view, &p)).transpose()?;
        let record = records.set_parent(&id, parent.clone(), reason, context())?;
        let text = confirmation(
            &id,
            &format!(
                "{}Parent: {}",
                if record.is_none() { "No changes  " } else { "" },
                parent
                    .map(|p| p.to_string())
                    .unwrap_or_else(|| "(none)".into())
            ),
        );
        Ok((record, text))
    })
}
pub(super) fn condition(command: Condition) -> Result<Output> {
    let (value, command, reason) = match command {
        Condition::Set {
            id,
            command,
            reason,
        } => (id, command, reason),
        Condition::Unapproved => return super::read::unapproved(),
        Condition::Allow { id, digest } => return allow(id, digest),
        Condition::Unset { id, reason } => {
            return mutate(reason.is_some(), |records, view| {
                let id = resolve(view, &id)?;
                let record = records.set_condition(&id, None, reason, context())?;
                let text = confirmation(
                    &id,
                    if record.is_none() {
                        "No changes"
                    } else {
                        "Condition unset"
                    },
                );
                Ok((record, text))
            });
        }
    };
    let reason_supplied = reason.is_some();
    let (location, mut store) = open()?;
    let target = RefCell::new(None);
    let (mut text, saved, id, store_id) = store
        .update(|header, records, view| {
            let id = resolve(view, &value)?;
            *target.borrow_mut() = Some(id.clone());
            let record = records.set_condition(&id, Some(command.clone()), reason, context())?;
            let mut text = confirmation(
                &id,
                if record.is_none() {
                    "No changes"
                } else {
                    "Condition updated"
                },
            );
            if record.is_none() && reason_supplied {
                text = format!(
                    "{}  Reason not saved; use axon note add to record it.\n",
                    text.trim_end()
                );
            }
            let saved = record.is_some();
            Ok((
                record.into_iter().map(Entry::Record).collect(),
                (text, saved, id, header.store.clone()),
            ))
        })
        .map_err(|error| approval_after_unknown(error, &target, &command))?;
    if saved {
        let mut out = output(text, true);
        out.trailer = approve_published(&location, &store_id, &id, &command);
        return Ok(out);
    }
    // The stored command is already this one: no record, but the caller vouched for it.
    let mut out = output(String::new(), false);
    match approval::approve(&location, &store_id, &approval::digest(&command)) {
        Ok(Added::New) => {
            text.push_str(&confirmation(&id, "Allowed condition"));
            text.push_str(&command_lines(&command, "  "));
            out.publication = Publication::Approval(id.to_string());
        }
        Ok(Added::Already) => {}
        Err(WriteError::NotApplied(problem)) => {
            out.trailer = format!(
                "{} approval not saved ({})\n",
                display::error_label(),
                display::line(problem.detail())
            );
            out.failed = true;
        }
        Err(WriteError::Unknown(problem)) => {
            out.trailer = format!(
                "{} approval result unknown ({}); check whether {id} is listed by axon condition unapproved\n",
                display::error_label(),
                display::line(problem.detail())
            );
            out.failed = true;
        }
    }
    out.text = text;
    Ok(out)
}
pub(super) fn dependency(command: Dependency) -> Result<Output> {
    let (value, needs, add, reason) = match command {
        Dependency::Add { id, needs, reason } => (id, needs, true, reason),
        Dependency::Rm { id, needs, reason } => (id, needs, false, reason),
    };
    mutate(reason.is_some(), |records, view| {
        let id = resolve(view, &value)?;
        // A removal names one of the Entity's own dependencies, which need not exist as an
        // Entity (a violation Git left behind); an addition names an Entity.
        let needs = if add {
            resolve(view, &needs)?
        } else {
            match resolve_dependency(view, &id, &needs)? {
                Some(target) => target,
                None => resolve(view, &needs)?,
            }
        };

        let record = if add {
            records.add_dependency(&id, &needs, reason, context())?
        } else {
            records.remove_dependency(&id, &needs, reason, context())?
        };
        let result = match (add, record.is_some()) {
            (true, true) => "Dependency added:",
            (false, true) => "Dependency removed:",
            (true, false) => "No changes  Dependency already present:",
            (false, false) => "No changes  Dependency already absent:",
        };
        Ok((record, confirmation(&id, &format!("{result} {needs}"))))
    })
}
/// The dependency of the Entity that `value` names: completely, or by its whole random part
/// when `value` is not the complete ID of any Entity. None when no dependency matches, an
/// error when several do.
fn resolve_dependency(view: &View, id: &EntityId, value: &str) -> Result<Option<EntityId>> {
    let Some(current) = view.current(id) else {
        return Ok(None);
    };
    if let Some(exact) = current.needs.iter().find(|need| need.as_ref() == value) {
        return Ok(Some(exact.clone()));
    }
    if let Ok(exact) = EntityId::try_from(value.to_owned())
        && (view.is_known(&exact) || view.noted_only().contains(&exact))
    {
        return Ok(None);
    }
    let matches: Vec<_> = current
        .needs
        .iter()
        .filter(|need| random_part(need) == Some(value))
        .collect();
    match matches.as_slice() {
        [] => Ok(None),
        [found] => Ok(Some((*found).clone())),
        ids => Err(axon::Error::Invalid(format!(
            "ambiguous dependency {value}: {}",
            ids.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}
pub(super) fn convert(value: String, kind: Kind, reason: Option<String>) -> Result<Output> {
    mutate(reason.is_some(), |records, view| {
        let id = resolve(view, &value)?;
        let record = records.convert(&id, kind, reason, context())?;
        let text = confirmation(
            &id,
            &match &record {
                Some(record) => converted(
                    view.current(&id).expect("settled Entity").kind,
                    record.after.kind,
                ),
                None => format!("No changes  Kind: {kind:?}"),
            },
        );
        Ok((record, text))
    })
}
/// `axon resolve ID --head RECORD_ID`: one resolve record that takes the head's value. The
/// situation after it (with `+Invalid` when a violation remains) is derived from the record
/// set with the new record added, without evaluating conditions.
pub(super) fn resolve_conflict(
    value: String,
    head: String,
    reason: Option<String>,
) -> Result<Output> {
    mutate(reason.is_some(), |records, view| {
        let id = resolve(view, &value)?;
        let head = RecordId::try_from(head.as_str())?;
        let record = records.resolve(&id, &head, reason, context())?;
        // The situation is read from a set that holds the new record, so that the store and
        // the view derived from it agree.
        let mut after = records.clone();
        after.insert(Entry::Record(record.clone()))?;
        let derived = after.view()?;
        let key = derived.key(&id).expect("resolved Entity is known");
        let situation = situation_label(&axon::read::View::new(&after, &derived).row(key, None));
        Ok((
            Some(record),
            confirmation(&id, &format!("Resolved: {head}  {situation}")),
        ))
    })
}
pub(super) fn transition(args: Change, operation: Operation) -> Result<Output> {
    mutate(args.reason.is_some(), |records, view| {
        let id = resolve(view, &args.id)?;
        let record = records.perform(&id, operation, args.reason, context())?;
        let effect = match operation {
            Operation::Accept => "Accepted  NotStarted",
            Operation::Withdraw => "Withdrawn  Undecided",
            Operation::Start => "Started  InProgress",
            Operation::Release => "Released  NotStarted",
            Operation::Complete => "Completed",
            Operation::Cancel => "Cancelled",
            Operation::Reconsider => "Reconsidered  Undecided",
            Operation::Reopen => "Reopened  NotStarted",
        };
        Ok((Some(record), confirmation(&id, effect)))
    })
}

/// `axon condition allow ID [--digest DIGEST]`: approves the condition the record set holds now.
/// No store lock is taken, since nothing is recorded; what is approved is the digest of the
/// string read here, so a later change of the condition is never approved by this call.
pub(super) fn allow(value: String, expected: Option<String>) -> Result<Output> {
    let opened = super::store::Read::open()?;
    // A random part could resolve to a complete ID someone else brought in by a record, so
    // only the complete ID is taken.
    let id: EntityId = value.clone().try_into()?;
    if opened.view.noted_only().contains(&id) {
        return Err(axon::Error::Invalid(format!(
            "{id} has no condition: the store holds only its Notes"
        )));
    }
    if !opened.view.is_known(&id) {
        return Err(axon::Error::Invalid(format!(
            "no Entity with the complete ID {value}; condition allow takes only a complete ID"
        )));
    }
    // The ID typed may also be meant as the random part of another ID; then which Entity is
    // meant is not certain, and the one that merely matches could be someone else's.
    let mut others: Vec<_> = opened
        .view
        .known()
        .chain(opened.view.noted_only())
        .filter(|other| random_part(other) == Some(value.as_str()))
        .map(ToString::to_string)
        .collect();
    if !others.is_empty() {
        others.sort();
        return Err(axon::Error::Invalid(format!(
            "{value} is also the random part of {}; approve by the ID you mean, written in full",
            others.join(", ")
        )));
    }
    let Some(current) = opened.view.current(&id) else {
        return Err(axon::Error::Invalid(format!(
            "{id} is conflicted; pick a head with axon resolve {id} before approving its condition"
        )));
    };
    let Some(command) = current.condition.as_deref() else {
        return Err(axon::Error::Invalid(format!("{id} has no condition")));
    };
    let digest = approval::digest(command);
    if let Some(expected) = expected
        && expected != digest
    {
        return Err(axon::Error::Invalid(format!(
            "the condition of {id} is not the one with digest {expected}; nothing was approved. The current condition is:\n{}",
            plain_command_lines(command, "  ").trim_end()
        )));
    }
    let (effect, publication) = match approval::approve(
        &opened.location,
        &opened.header.store,
        &digest,
    ) {
        Ok(Added::New) => ("Allowed condition", Publication::Approval(id.to_string())),
        Ok(Added::Already) => ("Condition already allowed", Publication::None),
        Err(WriteError::NotApplied(problem)) => {
            return Err(axon::Error::Invalid(format!(
                "not applied: approval not saved ({})",
                display::line(problem.detail())
            )));
        }
        Err(WriteError::Unknown(problem)) => {
            return Err(axon::Error::PublicationUnknown(format!(
                "Result unknown: the approval of this condition may be in effect ({}); check whether {id} is listed by axon condition unapproved\n{}",
                display::line(problem.detail()),
                plain_command_lines(command, "  ").trim_end()
            )));
        }
    };
    let mut out = output(
        format!(
            "{}{}",
            confirmation(&id, effect),
            command_lines(command, "  ")
        ),
        false,
    );
    out.publication = publication;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axon::lifecycle::{Label, record::Kind};
    use chrono::Utc;

    #[test]
    fn a_removal_resolves_among_the_dependencies_before_the_store() {
        let mut store = Store::new();
        let context = || Context {
            at: Utc::now(),
            recorder: None,
        };
        let register = |store: &mut Store, name: &str, needs: &[&str]| {
            let record = store
                .create(
                    name.to_string().try_into().unwrap(),
                    Current {
                        kind: Kind::Issue,
                        lifecycle: Lifecycle::NotStarted,
                        owner: None,
                        title: name.into(),
                        description: String::new(),
                        label: Label::Chore,
                        condition: None,
                        parent: None,
                        needs: needs
                            .iter()
                            .map(|n| n.to_string().try_into().unwrap())
                            .collect(),
                    },
                    context(),
                )
                .unwrap();
            store.insert(Entry::Record(record)).unwrap();
        };
        register(&mut store, "abc", &[]);
        register(&mut store, "xt-abc", &[]);
        register(&mut store, "t-twin-q", &[]);
        register(&mut store, "t-other-q", &[]);
        register(&mut store, "p-solo", &[]);
        register(&mut store, "r-solo", &[]);
        register(
            &mut store,
            "t-user",
            &["xt-abc", "t-twin-q", "t-other-q", "p-solo"],
        );
        let view = store.view().unwrap();
        let user: EntityId = "t-user".to_string().try_into().unwrap();
        let found = |value: &str| {
            resolve_dependency(&view, &user, value)
                .unwrap()
                .map(|id| id.to_string())
        };
        // A dependency named completely wins; a complete ID of another Entity resolves to
        // that Entity (none here), even when it is the random part of a dependency.
        assert_eq!(found("xt-abc").as_deref(), Some("xt-abc"));
        assert_eq!(found("abc"), None);
        // A random part unique among the dependencies resolves although the store has more.
        assert_eq!(found("solo").as_deref(), Some("p-solo"));
        // Part of a random part, or an ending that crosses a hyphen, names no dependency.
        for partial in ["sol", "olo", "twin-q", "-q", "o"] {
            assert_eq!(found(partial), None, "{partial}");
        }
        // A random part shared by several dependencies is refused.
        let error = resolve_dependency(&view, &user, "q")
            .unwrap_err()
            .to_string();
        assert!(error.contains("ambiguous dependency"), "{error}");
        assert_eq!(found("nothing"), None);
    }
}
