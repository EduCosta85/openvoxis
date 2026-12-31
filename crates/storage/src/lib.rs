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
 CREATE TABLE IF NOT EXISTS voices(id TEXT PRIMARY KEY,label TEXT NOT NULL,pair TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS examples(
 session TEXT REFERENCES demos(id) ON DELETE CASCADE,
 voice TEXT REFERENCES voices(id) ON DELETE CASCADE,
 channel TEXT CHECK(channel IN ('mic','system')), start INTEGER CHECK(start>=0),
 length INTEGER CHECK(length BETWEEN 1000 AND 6000), PRIMARY KEY(session,voice,channel,start));
 CREATE TABLE IF NOT EXISTS extras(
 id TEXT REFERENCES demos(id) ON DELETE CASCADE,key TEXT,value TEXT,PRIMARY KEY(id,key));
 CREATE TABLE IF NOT EXISTS queue(
 id TEXT PRIMARY KEY REFERENCES demos(id) ON DELETE CASCADE,tries INTEGER NOT NULL DEFAULT 0);
 CREATE TABLE IF NOT EXISTS details(
 id TEXT PRIMARY KEY REFERENCES demos(id) ON DELETE CASCADE,
 title TEXT DEFAULT '', notes TEXT DEFAULT '', tags TEXT DEFAULT '',
 starred INTEGER DEFAULT 0, transcript TEXT DEFAULT '');
 DROP TRIGGER IF EXISTS dequeue_update;
 DROP TRIGGER IF EXISTS dequeue_insert;
 UPDATE demos SET state='interrupted' WHERE state='running';
 ",
        )?;
        // Upgrade the original single-reference key in the same startup transaction.
        if conn.query_row(
            "SELECT pk FROM pragma_table_info('examples') WHERE name='start'",
            [],
            |row| row.get::<_, i64>(0),
        )? == 0
        {
            conn.execute_batch("ALTER TABLE examples RENAME TO previous_examples;
                CREATE TABLE examples(
                 session TEXT REFERENCES demos(id) ON DELETE CASCADE,
                 voice TEXT REFERENCES voices(id) ON DELETE CASCADE,
                 channel TEXT CHECK(channel IN ('mic','system')), start INTEGER CHECK(start>=0),
                 length INTEGER CHECK(length BETWEEN 1000 AND 6000), PRIMARY KEY(session,voice,channel,start));
                INSERT INTO examples SELECT session,voice,channel,start,length FROM previous_examples;
                DROP TABLE previous_examples;")?;
        }
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS voice_examples ON examples(voice,length DESC); COMMIT;",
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
    pub fn configure_capture(
        &self,
        id: &str,
        settings: &[(&str, String)],
        automatic: bool,
    ) -> Result<()> {
        let tx = self.0.unchecked_transaction()?;
        for (key, value) in settings {
            self.put(id, key, value)?;
        }
        if automatic {
            self.enqueue(id)?;
        }
        tx.commit()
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
        let tx = self.0.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO details(id,transcript) VALUES(?1,?2)
 ON CONFLICT(id) DO UPDATE SET transcript=excluded.transcript",
            params![id, text],
        )?;
        tx.execute("DELETE FROM queue WHERE id=?1", [id])?;
        tx.commit()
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

impl Store {
    pub fn import(&mut self, row: &Session) -> Result<()> {
        self.import_with_screens(row, None)
    }
    pub fn import_with_screens(&mut self, row: &Session, screens: Option<&str>) -> Result<()> {
        self.import_media(row, screens, "", None)
    }

    pub fn import_media(
        &mut self,
        row: &Session,
        screens: Option<&str>,
        expected: &str,
        retention: Option<i64>,
    ) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT INTO demos(id,started,duration,state) VALUES(?1,?2,?3,'completed')",
            params![row.id, row.started_ms, row.duration_ms],
        )?;
        tx.execute(
            "INSERT INTO details(id,title,notes,tags,starred,transcript) VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                row.id,
                row.title,
                row.notes,
                row.tags,
                row.starred,
                row.transcript
            ],
        )?;
        if let Some(events) = screens {
            tx.execute(
                "INSERT INTO extras(id,key,value) VALUES(?1,'screens',?2)",
                params![row.id, events],
            )?;
        }
        if !expected.is_empty() {
            tx.execute(
                "INSERT INTO extras(id,key,value) VALUES(?1,'expected_tracks',?2)",
                params![row.id, expected],
            )?;
        }
        if let Some(days) = retention {
            tx.execute(
                "INSERT INTO extras(id,key,value) VALUES(?1,'retention_days',?2)",
                params![row.id, days.to_string()],
            )?;
        }
        if row.transcript.trim().is_empty() {
            tx.execute("INSERT INTO queue(id) VALUES(?1)", [&row.id])?;
        }
        tx.commit()
    }
    pub fn delete(&self, id: &str) -> Result<()> {
        if self
            .0
            .execute("DELETE FROM demos WHERE id=?1 AND state!='running'", [id])?
            != 1
        {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    }
    pub fn completed(&self, id: &str) -> Result<bool> {
        self.0.query_row(
            "SELECT state!='running' FROM demos WHERE id=?1",
            [id],
            |r| r.get(0),
        )
    }
    pub fn interrupted_audio(&self) -> Result<Vec<String>> {
        let mut q = self.0.prepare(
            "SELECT id FROM demos WHERE state='interrupted' AND duration=0
             AND (EXISTS(SELECT 1 FROM queue q WHERE q.id=demos.id)
             OR EXISTS(SELECT 1 FROM extras e WHERE e.id=demos.id AND e.key='expected_tracks'))",
        )?;
        let rows = q.query_map([], |r| r.get(0))?;
        rows.collect()
    }
    pub fn recovered(&self, id: &str, duration: u64) -> Result<()> {
        self.0.execute(
            "UPDATE demos SET duration=?2 WHERE id=?1 AND state='interrupted' AND duration=0",
            params![id, duration],
        )?;
        Ok(())
    }
    pub fn reviews(&self) -> Result<Vec<String>> {
        let mut query = self.0.prepare(
            "SELECT d.id FROM demos d JOIN details t ON t.id=d.id
            JOIN extras e ON e.id=d.id AND e.key='assistant'
            WHERE d.state!='running' AND length(trim(t.transcript))>0
            AND CASE WHEN json_valid(e.value) THEN json_extract(e.value,'$.background')=1
            AND length(trim(json_extract(e.value,'$.reviewModel')))>0 ELSE 0 END
            ORDER BY d.rowid",
        )?;
        let rows = query.query_map([], |r| r.get(0))?;
        rows.collect()
    }
    pub fn queue_state(&self) -> Result<Vec<(String, i64)>> {
        let mut query=self.0.prepare("SELECT q.id,q.tries FROM queue q JOIN demos d ON q.id=d.id WHERE d.state!='running' ORDER BY q.rowid")?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }
    pub fn pending(&self) -> Result<Vec<String>> {
        let mut q = self
            .0
            .prepare("SELECT id FROM queue WHERE tries<3 ORDER BY rowid")?;
        let rows = q.query_map([], |r| r.get(0))?;
        rows.collect()
    }
    pub fn enqueue(&self, id: &str) -> Result<()> {
        self.0
            .execute("INSERT OR IGNORE INTO queue(id) VALUES(?1)", [id])?;
        Ok(())
    }
    pub fn undo_attempt(&self, id: &str) -> Result<()> {
        self.0
            .execute("UPDATE queue SET tries=max(0,tries-1) WHERE id=?1", [id])?;
        Ok(())
    }
    pub fn attempt(&self, id: &str) -> Result<()> {
        self.0
            .execute("UPDATE queue SET tries=tries+1 WHERE id=?1", [id])?;
        Ok(())
    }
    pub fn put(&self, id: &str, key: &str, value: &str) -> Result<()> {
        self.0.execute("INSERT INTO extras(id,key,value) VALUES(?1,?2,?3) ON CONFLICT(id,key) DO UPDATE SET value=excluded.value",params![id,key,value])?;
        Ok(())
    }
    pub fn get(&self, id: &str, key: &str) -> Result<String> {
        self.0.query_row(
            "SELECT coalesce((SELECT value FROM extras WHERE id=?1 AND key=?2),'')",
            params![id, key],
            |r| r.get(0),
        )
    }
}

#[test]
fn queue_attempts_and_cascade() {
    let db = Store::open(Path::new(":memory:")).unwrap();
    db.start(0).unwrap();
    let id = &db.list(0).unwrap()[0].id;
    assert!(db.delete(id).is_err());
    db.enqueue(id).unwrap();
    db.put(id, "chat", "hello").unwrap();
    for _ in 0..3 {
        assert_eq!(db.pending().unwrap().len(), 1);
        db.attempt(id).unwrap();
    }
    assert!(db.pending().unwrap().is_empty());
    assert!(db.queue_state().unwrap().is_empty());
    db.stop(id, 1).unwrap();
    assert_eq!(db.queue_state().unwrap(), vec![(id.clone(), 3)]);
    db.undo_attempt(id).unwrap();
    assert_eq!(db.queue_state().unwrap(), vec![(id.clone(), 2)]);
    assert_eq!(db.pending().unwrap(), vec![id.clone()]);
    db.delete(id).unwrap();
    assert!(db.queue_state().unwrap().is_empty());
    assert_eq!(db.get(id, "chat").unwrap(), "");
}

impl Store {
    pub fn voices(&self) -> Result<Vec<(String, String, String)>> {
        let mut q = self
            .0
            .prepare("SELECT id,label,pair FROM voices ORDER BY rowid")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect()
    }
    /// Sample pointers belong to individual tracks. Identity embeddings belong
    /// to the voice library and may still be used by other meetings.
    pub fn tracks_removed(&self, id: &str, scope: &str, empty: bool) -> Result<()> {
        if !matches!(scope, "audio" | "mic" | "system") {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let tx = self.0.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM examples WHERE session=?1 AND (?2 OR channel=?3)",
            params![id, empty, scope],
        )?;
        if empty {
            tx.execute("DELETE FROM queue WHERE id=?1", [id])?;
            self.put(id, "expires", "-1")?;
        }
        tx.commit()
    }
    pub fn examples(&self, key: &str) -> Result<Vec<(String, String, u64, u64)>> {
        let mut query=self.0.prepare("SELECT session,channel,start,length FROM examples WHERE voice=?1 ORDER BY length DESC,rowid DESC")?;
        let rows = query.query_map([key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        rows.collect()
    }
    pub fn publish_voices(
        &mut self,
        id: &str,
        text: &str,
        pairs: Vec<(String, String)>,
        examples: std::collections::HashMap<String, Vec<(String, u64, u64)>>,
    ) -> Result<()> {
        if text.trim().is_empty() {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let tx = self.0.transaction()?;
        for (key, pair) in pairs {
            let label = format!(
                "Voice {}",
                key.get(6..12).ok_or(rusqlite::Error::InvalidQuery)?
            );
            tx.execute(
                "INSERT INTO voices(id,label,pair) VALUES(?1,?2,?3)",
                params![key, label, pair],
            )?;
        }
        tx.execute("DELETE FROM examples WHERE session=?1", [id])?;
        for (voice, previews) in examples {
            if previews.len() > 3 {
                return Err(rusqlite::Error::InvalidQuery);
            }
            for (source, start, length) in previews {
                tx.execute(
                "INSERT INTO examples(session,voice,channel,start,length) VALUES(?1,?2,?3,?4,?5)",
                params![id, voice, source, start, length],
            )?;
            }
        }
        tx.execute("INSERT INTO details(id,transcript) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET transcript=excluded.transcript",params![id,text])?;
        tx.execute("DELETE FROM queue WHERE id=?1", [id])?;
        tx.commit()
    }
    pub fn rename_voice(&self, id: &str, name: &str) -> Result<()> {
        if name.trim().is_empty()
            || self.0.execute(
                "UPDATE voices SET label=?2 WHERE id=?1",
                params![id, name.trim()],
            )? != 1
        {
            return Err(rusqlite::Error::InvalidQuery);
        }
        Ok(())
    }
    pub fn merge_voice(&mut self, source: &str, target: &str) -> Result<()> {
        self.merge_group(&[source.to_owned()], target, None)
    }

    pub fn merge_group(
        &mut self,
        sources: &[String],
        target: &str,
        name: Option<&str>,
    ) -> Result<()> {
        if sources.is_empty() {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let tx = self.0.transaction()?;
        if let Some(label) = name {
            if label.trim().is_empty()
                || tx.execute(
                    "UPDATE voices SET label=?1 WHERE id=?2",
                    params![label.trim(), target],
                )? != 1
            {
                return Err(rusqlite::Error::InvalidQuery);
            }
        }
        for source in sources {
            if source == target {
                return Err(rusqlite::Error::InvalidQuery);
            }
            tx.execute(
                "INSERT INTO examples(session,voice,channel,start,length)
                SELECT session,?2,channel,start,length FROM examples WHERE voice=?1
                ON CONFLICT(session,voice,channel,start) DO UPDATE SET length=excluded.length
                WHERE excluded.length>examples.length",
                params![source, target],
            )?;
            if tx.execute(
                "DELETE FROM voices WHERE id=?1 AND EXISTS(SELECT 1 FROM voices WHERE id=?2)",
                params![source, target],
            )? != 1
            {
                return Err(rusqlite::Error::InvalidQuery);
            }
            tx.execute("UPDATE details SET transcript=replace(transcript,?1,?2) WHERE instr(transcript,?1)>0",
                params![format!("] {source}: "),format!("] {target}: ")])?;
        }
        tx.commit()
    }
}

#[test]
fn merging_updates_previous_sessions_and_failed_publish_rolls_back() {
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    db.start(0).unwrap();
    let id = &db.list(1).unwrap()[0].id;
    db.stop(id, 2).unwrap();
    let profiles = vec![
        ("voice-abcdef".into(), "[]".into()),
        ("voice-123456".into(), "[]".into()),
    ];
    assert!(db
        .publish_voices("missing", "draft", profiles.clone(), Default::default())
        .is_err());
    assert!(db.voices().unwrap().is_empty());
    db.publish_voices(
        id,
        "[00:00] voice-abcdef: demo",
        profiles,
        [("voice-abcdef".into(), vec![("mic".into(), 1200, 3000)])].into(),
    )
    .unwrap();
    db.enqueue(id).unwrap();
    db.merge_voice("voice-abcdef", "voice-123456").unwrap();
    assert_eq!(
        db.examples("voice-123456").unwrap(),
        vec![(id.clone(), "mic".into(), 1200, 3000)]
    );
    assert!(db.examples("voice-abcdef").unwrap().is_empty());
    assert_eq!(db.pending().unwrap(), vec![id.clone()]);
    assert_eq!(
        db.list(2).unwrap()[0].transcript,
        "[00:00] voice-123456: demo"
    );
}

impl Store {
    pub fn due_audio(&self, now: i64) -> Result<Vec<String>> {
        let mut query = self.0.prepare(
            "SELECT id FROM extras WHERE key='expires'
            AND value=CAST(CAST(value AS INTEGER) AS TEXT)
            AND CAST(value AS INTEGER) BETWEEN 0 AND ?1
            ORDER BY CAST(value AS INTEGER)",
        )?;
        let rows = query.query_map([now], |r| r.get::<_, String>(0))?;
        let mut ids = vec![];
        for row in rows {
            let id = row?;
            if self.eligible(&id)? {
                ids.push(id);
            }
        }
        Ok(ids)
    }
    pub fn eligible(&self, id: &str) -> Result<bool> {
        self.0.query_row(
            "SELECT EXISTS(
        SELECT 1 FROM demos d JOIN details t ON d.id=t.id JOIN extras e ON d.id=e.id
        WHERE d.id=?1 AND d.state='completed' AND length(trim(t.transcript))>0
        AND e.key='all_tracks' AND e.value='yes'
        AND NOT EXISTS(SELECT 1 FROM queue q WHERE q.id=d.id)
        AND NOT EXISTS(SELECT 1 FROM extras a WHERE a.id=d.id AND a.key='assistant'
            AND CASE WHEN json_valid(a.value) THEN
            json_type(a.value)!='object' OR length(coalesce(json_extract(a.value,'$.reviewModel'),''))>0
            ELSE 1 END)
        )",
            [id],
            |r| r.get(0),
        )
    }
}
#[test]
fn retention_requires_every_track_and_no_pending_work() {
    let db = Store::open(Path::new(":memory:")).unwrap();
    db.start(0).unwrap();
    let id = &db.list(0).unwrap()[0].id;
    db.publish(id, "text").unwrap();
    db.stop(id, 1).unwrap();
    assert!(!db.eligible(id).unwrap());
    db.put(id, "all_tracks", "yes").unwrap();
    assert!(db.eligible(id).unwrap());
    db.enqueue(id).unwrap();
    assert!(!db.eligible(id).unwrap());
}

impl Store {
    pub fn current(&self, now: i64) -> Result<(String, i64)> {
        self.0.query_row(
            "SELECT id,started FROM demos WHERE state='running'",
            [],
            |r| Ok((r.get(0)?, elapsed(r.get(1)?, now))),
        )
    }
    pub fn notes(&self, id: &str) -> Result<String> {
        self.0.query_row(
            "SELECT coalesce((SELECT notes FROM details WHERE id=?1),'')",
            [id],
            |r| r.get(0),
        )
    }
    pub fn append(&self, id: &str, line: &str) -> Result<()> {
        self.0.execute("INSERT INTO details(id,notes)VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET notes=trim(notes||char(10)||excluded.notes)",params![id,line])?;
        Ok(())
    }
}

#[test]
fn repair_only_targets_interrupted_queued_sessions() {
    let db = Store::open(Path::new(":memory:")).unwrap();
    db.start(0).unwrap();
    let id = db.list(0).unwrap()[0].id.clone();
    db.enqueue(&id).unwrap();
    assert!(db.interrupted_audio().unwrap().is_empty());
    db.interrupt(&id).unwrap();
    assert_eq!(db.interrupted_audio().unwrap(), vec![id.clone()]);
    db.recovered(&id, 1234).unwrap();
    assert_eq!(db.list(0).unwrap()[0].duration_ms, 1234);
    assert!(db.interrupted_audio().unwrap().is_empty());
    assert_eq!(db.pending().unwrap(), vec![id.clone()]);
    db.publish(&id, "recovered").unwrap();
    assert!(db.pending().unwrap().is_empty());
}

#[test]
fn review_requires_new_consent_and_final_text() {
    let db = Store::open(Path::new(":memory:")).unwrap();
    db.start(0).unwrap();
    let id = db.list(0).unwrap()[0].id.clone();
    let allowed = r#"{"background":true,"reviewModel":"local"}"#;
    db.put(&id, "assistant", allowed).unwrap();
    db.stop(&id, 10).unwrap();
    assert!(db.reviews().unwrap().is_empty());
    db.publish(&id, "final text").unwrap();
    assert_eq!(db.reviews().unwrap(), vec![id.clone()]);
    for value in [
        "broken",
        r#"{"reviewModel":"legacy"}"#,
        r#"{"background":true}"#,
        r#"{"background":false,"reviewModel":"local"}"#,
    ] {
        db.put(&id, "assistant", value).unwrap();
        assert!(db.reviews().unwrap().is_empty());
    }
}

#[test]
fn live_notes_preserve_independent_marks() {
    let db = Store::open(Path::new(":memory:")).unwrap();
    db.start(0).unwrap();
    let (id, _) = db.current(100).unwrap();
    assert_eq!(db.notes(&id).unwrap(), "");
    db.append(&id, "[00:03] ★").unwrap();
    db.append(&id, "[00:04] demo").unwrap();
    assert_eq!(db.notes(&id).unwrap(), "[00:03] ★\n[00:04] demo");
}

#[test]
fn voice_group_merges_atomically_and_keeps_longer_example() {
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    db.start(0).unwrap();
    let id = db.list(1).unwrap()[0].id.clone();
    db.stop(&id, 10000).unwrap();
    let keys = ["voice-111111", "voice-222222", "voice-333333"];
    let bank = keys
        .iter()
        .map(|k| (k.to_string(), "[]".to_owned()))
        .collect();
    let examples = keys
        .iter()
        .enumerate()
        .map(|(i, k)| {
            (
                k.to_string(),
                vec![("mic".into(), 0, 1000 * (1 + i as u64))],
            )
        })
        .collect();
    db.publish_voices(&id, "[00:01] voice-222222: sample", bank, examples)
        .unwrap();
    assert!(db
        .merge_group(&[keys[1].into(), "absent".into()], keys[0], Some("New"))
        .is_err());
    assert_eq!(db.voices().unwrap().len(), 3);
    assert_eq!(db.examples(keys[0]).unwrap()[0].3, 1000);
    db.merge_group(&[keys[1].into(), keys[2].into()], keys[0], Some("Alex"))
        .unwrap();
    assert_eq!(db.voices().unwrap().len(), 1);
    assert_eq!(db.voices().unwrap()[0].1, "Alex");
    assert_eq!(db.examples(keys[0]).unwrap()[0].3, 3000);
    assert!(db.list(2).unwrap()[0].transcript.contains(keys[0]));
}

#[test]
fn overdue_audio_excludes_unreadable_decisions_and_pending_reviews() {
    let db = Store::open(Path::new(":memory:")).unwrap();
    db.start(0).unwrap();
    let id = db.list(0).unwrap()[0].id.clone();
    db.stop(&id, 10).unwrap();
    db.publish(&id, "complete").unwrap();
    db.put(&id, "all_tracks", "yes").unwrap();
    for invalid in ["-1", "10 days", "tomorrow", "", "0.5", "11"] {
        db.put(&id, "expires", invalid).unwrap();
        assert!(db.due_audio(10).unwrap().is_empty());
    }
    db.put(&id, "expires", "10").unwrap();
    for state in ["invalid", "[]", r#"{"reviewModel":"local"}"#] {
        db.put(&id, "assistant", state).unwrap();
        assert!(db.due_audio(10).unwrap().is_empty());
    }
    db.put(&id, "assistant", "{}").unwrap();
    assert_eq!(db.due_audio(10).unwrap(), vec![id]);
}

#[test]
fn interrupted_manual_recording_can_recover_without_starting_transcription() {
    let db = Store::open(Path::new(":memory:")).unwrap();
    db.start(0).unwrap();
    let id = db.list(0).unwrap()[0].id.clone();
    db.put(&id, "expected_tracks", "both").unwrap();
    db.interrupt(&id).unwrap();
    assert_eq!(db.interrupted_audio().unwrap(), vec![id.clone()]);
    db.recovered(&id, 2000).unwrap();
    assert!(db.pending().unwrap().is_empty());
    assert_eq!(db.list(0).unwrap()[0].duration_ms, 2000);
}

#[test]
fn migrates_old_voice_examples_and_keeps_three_per_session() {
    let path = std::env::temp_dir().join(format!("{}.sqlite", uuid::Uuid::new_v4()));
    let key = "voice-abcdef";
    let id;
    {
        let db = Store::open(&path).unwrap();
        db.start(0).unwrap();
        id = db.list(1).unwrap()[0].id.clone();
        db.stop(&id, 30000).unwrap();
        db.0.execute_batch("DROP TABLE examples;
          CREATE TABLE examples(session TEXT,voice TEXT,channel TEXT,start INTEGER,length INTEGER,PRIMARY KEY(session,voice));
          INSERT INTO voices VALUES('voice-abcdef','Sam','[]');").unwrap();
        db.0.execute(
            "INSERT INTO examples VALUES(?1,?2,'mic',1200,2000)",
            params![id, key],
        )
        .unwrap();
    }
    {
        let mut db = Store::open(&path).unwrap();
        assert_eq!(
            db.examples(key).unwrap(),
            vec![(id.clone(), "mic".into(), 1200, 2000)]
        );
        let refs = vec![
            ("mic".into(), 1200, 2000),
            ("system".into(), 5000, 4000),
            ("mic".into(), 12000, 5000),
        ];
        db.publish_voices(&id, "demo", vec![], [(key.into(), refs)].into())
            .unwrap();
        assert!(db
            .publish_voices(
                &id,
                "changed",
                vec![],
                [(key.into(), vec![("mic".into(), 0, 1500); 4])].into()
            )
            .is_err());
    }
    {
        let db = Store::open(&path).unwrap();
        let refs = db.examples(key).unwrap();
        assert_eq!(refs.len(), 3);
        assert_eq!(refs[0].2, 12000);
        db.delete(&id).unwrap();
        assert!(db.examples(key).unwrap().is_empty());
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn failed_queue_insert_rolls_back_capture_settings() {
    let db = Store::open(Path::new(":memory:")).unwrap();
    db.start(0).unwrap();
    let id = &db.list(0).unwrap()[0].id;
    db.0.execute_batch("CREATE TRIGGER fail_queue BEFORE INSERT ON queue BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    let values = [
        ("expected_tracks", "both".to_owned()),
        ("language", "pt".to_owned()),
    ];
    assert!(db.configure_capture(id, &values, true).is_err());
    assert!(db.get(id, "expected_tracks").unwrap().is_empty());
    db.configure_capture(id, &values, false).unwrap();
    assert_eq!(db.get(id, "language").unwrap(), "pt");
    assert!(db.queue_state().unwrap().is_empty());
}

#[test]
fn deleting_tracks_retains_text_and_identity_but_retires_unused_work() {
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    db.start(0).unwrap();
    let id = &db.list(1).unwrap()[0].id;
    db.stop(id, 2000).unwrap();
    let voice = "voice-abcdef";
    db.publish_voices(
        id,
        "Original",
        vec![(voice.into(), "[]".into())],
        [(
            voice.into(),
            vec![("mic".into(), 0, 1500), ("system".into(), 100, 1200)],
        )]
        .into(),
    )
    .unwrap();
    db.put(id, "screens", "[]").unwrap();
    db.put(id, "expires", "123").unwrap();
    db.enqueue(id).unwrap();
    db.tracks_removed(id, "mic", false).unwrap();
    assert_eq!(
        db.examples(voice).unwrap(),
        vec![(id.clone(), "system".to_string(), 100, 1200)]
    );
    assert_eq!(db.get(id, "expires").unwrap(), "123");
    assert_eq!(db.queue_state().unwrap().len(), 1);
    db.tracks_removed(id, "system", true).unwrap();
    assert!(db.examples(voice).unwrap().is_empty());
    assert!(db.queue_state().unwrap().is_empty());
    assert_eq!(db.get(id, "expires").unwrap(), "-1");
    assert_eq!(db.get(id, "screens").unwrap(), "[]");
    assert_eq!(db.list(3).unwrap()[0].transcript, "Original");
    db.delete(id).unwrap();
    assert_eq!(db.get(id, "screens").unwrap(), "");
    assert_eq!(db.voices().unwrap().len(), 1);
}
