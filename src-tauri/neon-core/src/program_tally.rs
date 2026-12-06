//! PROGRAM_TALLY (#583): how often each program ran, folded into joined
//! walks by History's merge rule. Shared by the PC's Programs page
//! (`history::program_tally`) and the phone's quick start widget
//! (`pocket_haven::program_picks`).

use rusqlite::Connection;
use serde::Serialize;

/// PROGRAM_TALLY (#583): how often one program ran, for its Programs row.
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct ProgramTally {
    /// The program's id (`sessions.program_runs`, #603), so a renamed program
    /// keeps its tally and two programs of one name have one each.
    pub program_id: u32,
    /// Joined walks that ran the program, counted as History counts them.
    pub walks: u32,
    /// Metres of those joined walks, whole walks as History's program filter totals them.
    pub meters: f64,
    /// End of the newest of those walks.
    #[ts(type = "number")]
    pub last_end_ms: i64,
}

/// One saved session as PROGRAM_TALLY reads it: start, end, metres, the
/// device that recorded it (`None` here) and the ids of the programs it ran.
type TallyRow = (i64, i64, f64, Option<String>, Vec<u32>);

/// Tallies per program id from sessions in `(start_time, id)` order, folded
/// into joined walks by History's `GROUPS_SQL` rule (a session from the same device
/// starting within `merge` ms of the previous one's end joins its walk). A
/// joined walk counts once for each program any of its parts ran. Newest
/// last run first. Pure.
pub fn tally_programs(rows: &[TallyRow], merge: i64) -> Vec<ProgramTally> {
    let mut out: Vec<ProgramTally> = Vec::new();
    let mut walk: (Vec<u32>, f64, i64) = (Vec::new(), 0.0, i64::MIN);
    let mut prev: Option<(i64, &Option<String>)> = None;
    let close = |walk: &mut (Vec<u32>, f64, i64), out: &mut Vec<ProgramTally>| {
        for program_id in walk.0.drain(..) {
            match out.iter_mut().find(|t| t.program_id == program_id) {
                Some(t) => {
                    t.walks += 1;
                    t.meters += walk.1;
                    t.last_end_ms = t.last_end_ms.max(walk.2);
                }
                None => out.push(ProgramTally {
                    program_id,
                    walks: 1,
                    meters: walk.1,
                    last_end_ms: walk.2,
                }),
            }
        }
        *walk = (Vec::new(), 0.0, i64::MIN);
    };
    for (start, end, meters, device, ids) in rows {
        if prev.is_some_and(|(end, d)| start - end >= merge || d != device) {
            close(&mut walk, &mut out);
        }
        prev = Some((*end, device));
        walk.1 += meters;
        walk.2 = walk.2.max(*end);
        for id in ids {
            if !walk.0.contains(id) {
                walk.0.push(*id);
            }
        }
    }
    close(&mut walk, &mut out);
    out.sort_by(|a, b| {
        b.last_end_ms
            .cmp(&a.last_end_ms)
            .then(a.program_id.cmp(&b.program_id))
    });
    out
}

/// PROGRAM_TALLY over every saved walk. It reads five columns of the whole
/// table, as the History totals do; the page asks once per History refresh.
pub fn program_tallies(
    conn: &Connection,
    merge_minutes: u32,
) -> rusqlite::Result<Vec<ProgramTally>> {
    let mut stmt = conn.prepare(
        "SELECT start_time, end_time, distance_meters, source_device_id, program_runs
         FROM sessions ORDER BY start_time, id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            let runs: Vec<crate::programs::ProgramRan> = r
                .get::<_, Option<String>>(4)?
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                runs.iter().filter_map(|p| p.id).collect(),
            ))
        })?
        .collect::<rusqlite::Result<Vec<TallyRow>>>()?;
    Ok(tally_programs(&rows, i64::from(merge_minutes) * 60_000))
}
