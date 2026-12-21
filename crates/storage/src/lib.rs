use meeting_core::{elapsed, Session, Status};
use rusqlite::{params, Connection, Result};
use std::path::Path;

pub struct Store(Connection);
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "BEGIN IMMEDIATE;
 CREATE TABLE IF NOT EXISTS demos(
 id TEXT PRIMARY KEY, started INTEGER NOT NULL, duration INTEGER NOT NULL DEFAULT 0,
 state TEXT NOT NULL CHECK(state IN ('running','completed','interrupted')));
 CREATE UNIQUE INDEX IF NOT EXISTS active ON demos(state) WHERE state='running';
 UPDATE demos SET state='interrupted' WHERE state='running';
 COMMIT;",
        )?;
        Ok(Self(conn))
    }
    pub fn start(&self, now: i64) -> Result<()> {
        self.0.execute(
            "INSERT INTO demos(id,started,state) VALUES(?1,?2,'running')",
            params![uuid::Uuid::new_v4().to_string(), now],
        )?;
        Ok(())
    }
    pub fn stop(&self, id: &str, now: i64) -> Result<()> {
        let count = self.0.execute(
            "UPDATE demos SET state='completed', duration=max(0,?2-started)
             WHERE id=?1 AND state='running'",
            params![id, now],
        )?;
        if count == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    }
    pub fn list(&self, now: i64) -> Result<Vec<Session>> {
        let mut q = self
            .0
            .prepare("SELECT id,started,duration,state FROM demos ORDER BY rowid DESC")?;
        let rows = q.query_map([], |r| {
            let started_ms = r.get(1)?;
            let status = match r.get::<_, String>(3)?.as_str() {
                "running" => Status::Running,
                "completed" => Status::Completed,
                _ => Status::Interrupted,
            };
            Ok(Session {
                id: r.get(0)?,
                started_ms,
                duration_ms: if status == Status::Running {
                    elapsed(started_ms, now)
                } else {
                    r.get(2)?
                },
                status,
            })
        })?;
        rows.collect()
    }
}
#[test]
fn reopen_preserves_completed_and_recovers_interrupted() {
    let file = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    {
        let db = Store::open(&file).unwrap();
        db.start(10).unwrap();
        assert!(db.start(11).is_err());
        let first = &db.list(20).unwrap()[0];
        assert_eq!(first.duration_ms, 10);
        db.stop(&first.id, 30).unwrap();
        db.start(35).unwrap();
        assert!(db.stop(&first.id, 40).is_err());
    }
    let rows = Store::open(&file).unwrap().list(60).unwrap();
    assert_eq!(rows[0].status, Status::Interrupted);
    assert_eq!(rows[1].status, Status::Completed);
    assert_eq!(rows[1].duration_ms, 20);
    std::fs::remove_file(file).unwrap();
}
