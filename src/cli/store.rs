use axon::{
    Result, approval,
    file::Store,
    lifecycle::{Context, EntityId, Header, record},
    location::Location,
    read,
};

pub(super) fn context() -> Context {
    axon::context_now()
}
/// The random part of an Entity ID: what follows its last hyphen. A generated random part
/// holds no hyphen while a prefix may; an ID without a hyphen has none.
pub(super) fn random_part(id: &EntityId) -> Option<&str> {
    id.as_ref().rsplit_once('-').map(|(_, random)| random)
}
/// Resolves a complete ID, or the whole random part of exactly one ID, among the Entities of
/// the view, including one that has only Notes: its Notes are readable, and the operations
/// that need a record reject it themselves. A shorter part of an ID resolves to nothing, so
/// that a mistyped or cut-off ID cannot name another Entity.
pub(super) fn resolve(view: &record::View, value: &str) -> Result<EntityId> {
    let exact: EntityId = value.to_owned().try_into()?;
    // A complete ID always resolves to itself, even when it is also the random part of
    // another ID.
    if view.is_known(&exact) || view.noted_only().contains(&exact) {
        return Ok(exact);
    }
    let mut matches: Vec<_> = view
        .known()
        .chain(view.noted_only())
        .filter(|id| random_part(id) == Some(value))
        .cloned()
        .collect();
    matches.sort();
    match matches.as_slice() {
        [id] => Ok(id.clone()),
        [] => Err(axon::Error::Invalid(format!("no such Entity: {value}"))),
        ids => Err(axon::Error::Invalid(format!(
            "ambiguous Entity ID {value}: {}",
            ids.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}
pub(super) fn fresh_entity_id(prefix: &str, view: &record::View) -> Result<EntityId> {
    fresh_entity_id_with(view, || record::new_entity_id(prefix).map_err(Into::into))
}
pub(super) fn fresh_entity_id_with(
    view: &record::View,
    mut generate: impl FnMut() -> Result<EntityId>,
) -> Result<EntityId> {
    for _ in 0..100 {
        let id = generate()?;
        if !view.is_known(&id) && !view.noted_only().contains(&id) {
            return Ok(id);
        }
    }
    Err(axon::Error::Invalid(
        "could not allocate a unique Entity ID after 100 attempts".into(),
    ))
}
pub(super) fn open() -> Result<(Location, Store)> {
    let location = Location::discover(&std::env::current_dir()?, false)?;
    let store = location.open()?;
    Ok((location, store))
}
/// The record set and its derived view, for reads. Conflicts, violations and gaps do not
/// stop a read; a one-line notice about them goes to stderr.
pub(super) struct Read {
    pub(super) location: Location,
    pub(super) header: Header,
    pub(super) records: record::Store,
    pub(super) view: record::View,
}
impl Read {
    pub(super) fn open() -> Result<Self> {
        let (location, store) = open()?;
        let (header, records, view) = store.read()?;
        Ok(Self {
            location,
            header,
            records,
            view,
        })
    }
    /// Whether any settled Entity has a condition.
    pub(super) fn has_conditions(&self) -> bool {
        self.view
            .known()
            .any(|id| self.view.current(id).is_some_and(|c| c.condition.is_some()))
    }
    /// The approvals of this store, read now: after the records, once per read.
    pub(super) fn approvals(&self) -> std::result::Result<approval::Approvals, approval::Problem> {
        approval::read(&self.location, &self.header.store)
    }
    pub(super) fn read(&self) -> read::View<'_> {
        read::View::new(&self.records, &self.view)
    }
    /// The stderr notice a list or detail carries when the store is not clean.
    pub(super) fn notice(&self) -> String {
        self.notice_excluding(0)
    }
    /// The notice for a read that shows `shown` of the conflicted Entities itself: the
    /// other conflicts, the violations and the gaps.
    pub(super) fn notice_excluding(&self, shown: usize) -> String {
        let conflicted = self.view.conflicted().len().saturating_sub(shown);
        let violations = self.view.violations().len();
        let gaps = self.view.gaps().len() + self.view.noted_only().len();
        if conflicted + violations + gaps == 0 {
            return String::new();
        }
        let mut parts = Vec::new();
        if conflicted > 0 {
            parts.push(format!("{conflicted} conflicted"));
        }
        if violations > 0 {
            parts.push(format!("{violations} violations"));
        }
        if gaps > 0 {
            parts.push(format!("{gaps} with missing records"));
        }
        format!(
            "Store needs attention: {}; run axon storage check\n",
            parts.join(", ")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axon::lifecycle::record::{Current, Entry, Kind, Lifecycle, Store};
    use std::collections::BTreeSet;
    #[test]
    fn collisions_retry_until_an_unused_id_is_generated() {
        let mut store = Store::new();
        let first: EntityId = "p-abcdef".to_string().try_into().unwrap();
        let record = store
            .create(
                first.clone(),
                Current {
                    kind: Kind::Issue,
                    lifecycle: Lifecycle::Undecided,
                    owner: None,
                    title: "original".into(),
                    description: String::new(),
                    label: axon::lifecycle::Label::Chore,
                    condition: None,
                    parent: None,
                    needs: BTreeSet::new(),
                },
                context(),
            )
            .unwrap();
        store.insert(Entry::Record(record)).unwrap();
        let view = store.view().unwrap();
        let mut suffixes = ["abcdef", "123456"].into_iter();
        assert_eq!(
            fresh_entity_id_with(&view, || Ok(format!("p-{}", suffixes.next().unwrap())
                .try_into()
                .unwrap()))
            .unwrap()
            .to_string(),
            "p-123456"
        );
    }
}
