//! DATA_HAVEN's pull of walks and device names (#554) is neon-core's
//! `cloud::pull`, shared with the phone. The tests here cover how it meets
//! the desktop's outbox.

pub use neon_core::cloud::pull::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::firestore::test_support::{samples, walk};
    use crate::cloud::firestore::CloudWalk;
    use crate::data_haven::outbox;
    use crate::persistence::memory_db;
    use rusqlite::params;

    const ME: &str = "pc-1";
    const PHONE: &str = "phone-1";

    fn cloud(id: &str, updated: i64) -> CloudWalk {
        CloudWalk {
            cloud_id: id.into(),
            updated_ms: updated,
            deleted: false,
            device_id: PHONE.into(),
            totals: walk(),
        }
    }

    #[test]
    fn a_backup_of_a_pulled_walks_strava_state_goes_up_as_the_phones_walk() {
        let mut conn = memory_db();
        let w = cloud("c1", 10);
        let id = store_walk(&mut conn, &w, &samples(3, walk().start_ms), 1, None, 99).unwrap();
        assert!(outbox::walk_edited(&conn, id, outbox::Kind::Totals, 5).unwrap());
    }

    #[test]
    fn a_pulled_tombstone_leaves_no_tombstone_in_the_outbox() {
        let mut conn = memory_db();
        let w = cloud("c1", 10);
        let id = store_walk(&mut conn, &w, &samples(3, 0), 1, None, 1).unwrap();
        delete_walk(&mut conn, id).unwrap();
        assert_eq!(outbox::counts(&conn, None).unwrap().waiting, 0);
    }

    #[test]
    fn a_delete_waiting_in_the_outbox_wins_over_the_cloud_copy() {
        let mut conn = memory_db();
        let w = cloud("c1", 10);
        let id = store_walk(&mut conn, &w, &[], 0, None, 1).unwrap();
        {
            let tx = conn.transaction().unwrap();
            assert!(outbox::tombstone_before_delete(&tx, id, 5).unwrap());
            tx.execute("DELETE FROM sessions WHERE id = ?1", params![id])
                .unwrap();
            tx.commit().unwrap();
        }
        let mut newer = w.clone();
        newer.updated_ms = 50;
        assert_eq!(plan_walk(&conn, &newer, ME, None).unwrap(), Plan::Skip);
    }
}
