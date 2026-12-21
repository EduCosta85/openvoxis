use meeting_core::{elapsed, Session, Status};
use rusqlite::{params, Connection, Result};
use std::path::Path;

pub struct Store(Connection);
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA foreign_keys=ON; BEGIN IMMEDIATE;
 CREATE TABLE IF NOT EXISTS demos(
 id TEXT PRIMARY KEY, started INTEGER NOT NULL, duration INTEGER NOT NULL DEFAULT 0,
 state TEXT NOT NULL CHECK(state IN ('running','completed','interrupted')));
 CREATE UNIQUE INDEX IF NOT EXISTS active ON demos(state) WHERE state='running';
 CREATE TABLE IF NOT EXISTS details(
 id TEXT PRIMARY KEY REFERENCES demos(id) ON DELETE CASCADE,
 title TEXT DEFAULT '', notes TEXT DEFAULT '', tags TEXT DEFAULT '',
 starred INTEGER DEFAULT 0, transcript TEXT DEFAULT '');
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
    pub fn interrupt(&self, id: &str) -> Result<()> {
        self.0.execute(
            "UPDATE demos SET state='interrupted' WHERE id=?1 AND state='running'",
            [id],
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
    pub fn edit(
        &self,
        id: &str,
        title: &str,
        notes: &str,
        tags: &str,
        starred: bool,
    ) -> Result<()> {
        self.0.execute("INSERT INTO details(id,title,notes,tags,starred) VALUES(?1,?2,?3,?4,?5)
 ON CONFLICT(id) DO UPDATE SET title=excluded.title,notes=excluded.notes,tags=excluded.tags,starred=excluded.starred",params![id,title,notes,tags,starred])?;
        Ok(())
    }
    pub fn publish(&self, id: &str, text: &str) -> Result<()> {
        if text.trim().is_empty() {
            return Err(rusqlite::Error::InvalidQuery);
        }
        self.0.execute(
            "INSERT INTO details(id,transcript) VALUES(?1,?2)
 ON CONFLICT(id) DO UPDATE SET transcript=excluded.transcript",
            params![id, text],
        )?;
        Ok(())
    }
    pub fn list(&self, now: i64) -> Result<Vec<Session>> {
        let mut q = self
            .0
            .prepare("SELECT d.id,started,duration,state,coalesce(title,''),coalesce(notes,''),coalesce(tags,''),coalesce(starred,0),coalesce(transcript,'')
 FROM demos d LEFT JOIN details x ON x.id=d.id ORDER BY d.rowid DESC")?;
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
                title: r.get(4)?,
                notes: r.get(5)?,
                tags: r.get(6)?,
                starred: r.get(7)?,
                transcript: r.get(8)?,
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

#[test]
fn edits_and_failed_reprocessing_preserve_content() {
    let db = Store::open(Path::new(":memory:")).unwrap();
    db.start(0).unwrap();
    let id = &db.list(1).unwrap()[0].id;
    db.stop(id, 2).unwrap();
    db.publish(id, "First draft").unwrap();
    db.edit(id, "Planning", "Review", "team", true).unwrap();
    assert!(db.publish(id, "  ").is_err());
    let row = &db.list(3).unwrap()[0];
    assert_eq!(row.transcript, "First draft");
    assert_eq!(row.notes, "Review");
    assert!(row.starred);
}
