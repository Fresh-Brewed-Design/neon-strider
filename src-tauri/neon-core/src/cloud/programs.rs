//! Programs in the cloud (#553): `users/{uid}/programs/{cloud id}`, a random
//! id per program (each device numbers its programs its own way). A deletion
//! is a tombstone. The desktop (`data_haven/items.rs`) and the phone
//! (`pocket_haven.rs`, #560) build and read the same documents, to
//! `cloud/firestore.rules`, and plan with `cloud::items`.

use super::firestore::{self, Doc};
use crate::programs::{Program, ProgramStep};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// `cloud_items.kind` for programs.
pub const KIND_PROGRAM: &str = "program";
/// Settings key: the newest program change read from the cloud, per account.
pub const KEY_PROGRAMS_CURSOR: &str = "data_haven_pull_programs";

/// What syncs of a program: everything but its id here.
pub fn program_content(p: &Program) -> Value {
    json!({
        "name": p.name,
        "steps": p.steps,
        "repeatEveryMinutes": p.repeat_every_minutes,
        "note": p.note,
    })
}

/// `users/{uid}/programs/{cloud id}`.
pub fn program_fields(uid: &str, p: &Program, now: i64) -> BTreeMap<String, Value> {
    let mut f = Map::new();
    f.insert("ownerUid".into(), json!(uid));
    f.insert("localId".into(), json!(p.id));
    f.insert("name".into(), json!(p.name));
    f.insert(
        "steps".into(),
        serde_json::to_value(&p.steps).unwrap_or_else(|_| json!([])),
    );
    if let Some(note) = &p.note {
        f.insert("note".into(), json!(note));
    }
    if let Some(r) = p.repeat_every_minutes {
        f.insert("repeatEveryMinutes".into(), json!(f64::from(r)));
    }
    f.insert("updatedAtMs".into(), json!(now));
    f.insert("deleted".into(), json!(false));
    firestore::fields_of(&f)
}

/// A deleted program's document: the rules still want a name and a step.
pub fn program_tombstone(uid: &str, now: i64) -> BTreeMap<String, Value> {
    firestore::fields_of(
        json!({
            "ownerUid": uid,
            "name": "DELETED",
            "steps": [{}],
            "updatedAtMs": now,
            "deleted": true,
        })
        .as_object()
        .unwrap_or(&Map::new()),
    )
}

/// A program from its document (id 0: new here until placed).
pub fn program_from_doc(doc: &Doc) -> Option<Program> {
    let steps: Vec<ProgramStep> = serde_json::from_value(doc.fields.get("steps")?.clone()).ok()?;
    Some(Program {
        id: 0,
        name: doc.text("name")?.trim().to_string(),
        steps,
        repeat_every_minutes: doc.number("repeatEveryMinutes").map(|v| v as f32),
        note: doc.text("note").map(str::to_string),
    })
}

/// What first contact matches a program on: its name, trimmed, lower case.
pub fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Put a program from another device in `programs`: in place of `key`'s
/// program, or added with a new id from `next_id`. Returns its id here.
pub fn place_program(
    programs: &mut Vec<Program>,
    next_id: &mut u32,
    key: Option<u32>,
    mut p: Program,
) -> u32 {
    if let Some(slot) = key.and_then(|id| programs.iter_mut().find(|q| q.id == id)) {
        p.id = slot.id;
        *slot = p;
        return slot.id;
    }
    let floor = programs.iter().map(|q| q.id).max().unwrap_or(0) + 1;
    p.id = (*next_id).max(floor);
    *next_id = p.id + 1;
    let id = p.id;
    programs.push(p);
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_from_another_device_takes_its_match_or_a_new_id() {
        let mut list = crate::programs::seed_programs();
        let mut next = 50;
        let first = list[0].clone();
        let mut edited = first.clone();
        edited.name = "Renamed".into();
        assert_eq!(
            place_program(&mut list, &mut next, Some(first.id), edited),
            first.id
        );
        assert_eq!(list[0].name, "Renamed");
        let new_id = place_program(&mut list, &mut next, None, first);
        assert_eq!(new_id, 50);
        assert_eq!(next, 51);
    }

    #[test]
    fn names_match_whatever_their_case_and_spaces() {
        assert_eq!(name_key("  Workday "), name_key("workday"));
    }
}
