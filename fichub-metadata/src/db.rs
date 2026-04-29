use crate::models::{Fanfic, FanficUrl};
use rusqlite::{params, Connection, Result};
use std::path::{Path, PathBuf};

/// Returns the canonical path to the SQLite database for a given library root.
/// The DB lives alongside the books: `<library_root>/fichub_custodian.sqlite`
pub fn db_path_for_library(library_root: &str) -> PathBuf {
    PathBuf::from(library_root).join("fichub_custodian.sqlite")
}

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn new<P: AsRef<Path>>(path: P) -> Result<Self> {
        let conn = Connection::open(path)?;
        let db = Self { conn };
        db.init()?;
        Ok(db)
    }

    fn init(&self) -> Result<()> {
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS fichub_metadata (
                id INTEGER PRIMARY KEY AUTOINCREMENT, 
                fichub_id VARCHAR(255), 
                title VARCHAR(255), 
                author VARCHAR(255), 
                author_local_id VARCHAR(255),
                author_url VARCHAR(512),
                chapters INTEGER, 
                created VARCHAR(255), 
                description TEXT, 
                rated VARCHAR(255), 
                language VARCHAR(255), 
                genre VARCHAR(255), 
                characters VARCHAR(255), 
                reviews INTEGER, 
                favs INTEGER, 
                follows INTEGER, 
                status VARCHAR(255), 
                words INTEGER, 
                fic_last_updated VARCHAR(255), 
                db_last_updated VARCHAR(255), 
                source VARCHAR(255) UNIQUE,
                file_path VARCHAR(512),
                file_hash VARCHAR(255),
                remote_fic_last_updated VARCHAR(255),
                remote_chapters INTEGER,
                remote_file_hash VARCHAR(255),
                last_checked VARCHAR(255)
            );",
            [],
        )?;

        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS fichub_urls (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                fanfic_id INTEGER,
                url_type VARCHAR(50),
                url TEXT,
                FOREIGN KEY(fanfic_id) REFERENCES fichub_metadata(id) ON DELETE CASCADE
            );",
            [],
        )?;

        // Migrations
        let _ = self.conn.execute("ALTER TABLE fichub_metadata ADD COLUMN file_hash VARCHAR(255)", []);
        let _ = self.conn.execute("ALTER TABLE fichub_metadata ADD COLUMN remote_file_hash VARCHAR(255)", []);
        let _ = self.conn.execute("ALTER TABLE fichub_metadata ADD COLUMN file_path VARCHAR(512)", []);
        let _ = self.conn.execute("ALTER TABLE fichub_metadata ADD COLUMN remote_fic_last_updated VARCHAR(255)", []);
        let _ = self.conn.execute("ALTER TABLE fichub_metadata ADD COLUMN remote_chapters INTEGER", []);
        let _ = self.conn.execute("ALTER TABLE fichub_metadata ADD COLUMN last_checked VARCHAR(255)", []);
        let _ = self.conn.execute("ALTER TABLE fichub_metadata ADD COLUMN author_local_id VARCHAR(255)", []);
        let _ = self.conn.execute("ALTER TABLE fichub_metadata ADD COLUMN author_url VARCHAR(512)", []);

        Ok(())
    }

    pub fn insert_or_update_fanfic(&self, fic: &Fanfic) -> Result<()> {
        tracing::debug!(
            "DB UPSERT | title={:?} | author={:?} | source={:?} | chapters={:?} | words={:?} | file={:?}",
            fic.title, fic.author, fic.source, fic.chapters, fic.words, fic.file_path
        );

        // Use a transaction to ensure both tables are updated atomically
        let mut conn = Connection::open(self.conn.path().unwrap())?; // Re-opening simplified for the tool, typically you'd use self.conn but we need mut for tx
        let tx = conn.transaction()?;

        {
            tx.execute(
                "INSERT INTO fichub_metadata (
                fichub_id, title, author, author_local_id, author_url, chapters, created, description, rated, 
                language, genre, characters, reviews, favs, follows, status, 
                words, fic_last_updated, db_last_updated, source, file_path, file_hash,
                remote_fic_last_updated, remote_chapters, remote_file_hash, last_checked
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26
            ) ON CONFLICT(source) DO UPDATE SET 
                fichub_id=COALESCE(excluded.fichub_id, fichub_metadata.fichub_id),
                title=excluded.title, 
                author=excluded.author, 
                author_local_id=COALESCE(excluded.author_local_id, fichub_metadata.author_local_id),
                author_url=COALESCE(excluded.author_url, fichub_metadata.author_url),
                chapters=excluded.chapters,
                words=excluded.words,
                status=excluded.status,
                description=COALESCE(excluded.description, fichub_metadata.description),
                rated=COALESCE(excluded.rated, fichub_metadata.rated),
                language=COALESCE(excluded.language, fichub_metadata.language),
                genre=COALESCE(excluded.genre, fichub_metadata.genre),
                characters=COALESCE(excluded.characters, fichub_metadata.characters),
                reviews=COALESCE(excluded.reviews, fichub_metadata.reviews),
                favs=COALESCE(excluded.favs, fichub_metadata.favs),
                follows=COALESCE(excluded.follows, fichub_metadata.follows),
                created=COALESCE(excluded.created, fichub_metadata.created),
                fic_last_updated=excluded.fic_last_updated, 
                db_last_updated=excluded.db_last_updated,
                file_path=COALESCE(excluded.file_path, fichub_metadata.file_path),
                file_hash=COALESCE(excluded.file_hash, fichub_metadata.file_hash),
                remote_fic_last_updated=COALESCE(excluded.remote_fic_last_updated, fichub_metadata.remote_fic_last_updated),
                remote_chapters=COALESCE(excluded.remote_chapters, fichub_metadata.remote_chapters),
                remote_file_hash=COALESCE(excluded.remote_file_hash, fichub_metadata.remote_file_hash),
                last_checked=COALESCE(excluded.last_checked, fichub_metadata.last_checked)
            ;",
                params![
                    fic.fichub_id, fic.title, fic.author, fic.author_local_id, fic.author_url, fic.chapters, fic.created, fic.description,
                    fic.rated, fic.language, fic.genre, fic.characters, fic.reviews, fic.favs,
                    fic.follows, fic.status, fic.words, fic.fic_last_updated, fic.db_last_updated, fic.source, fic.file_path, fic.file_hash,
                    fic.remote_fic_last_updated, fic.remote_chapters, fic.remote_file_hash, fic.last_checked
                ],
            )?;

            // Get the ID of the fanfic (either new or existing)
            let fanfic_id: i32 = tx.query_row(
                "SELECT id FROM fichub_metadata WHERE source = ?",
                [fic.source.as_deref().unwrap_or("")],
                |row| row.get(0),
            )?;

            // Refresh URLs
            tx.execute("DELETE FROM fichub_urls WHERE fanfic_id = ?", [fanfic_id])?;
            for url_info in &fic.download_urls {
                tx.execute(
                    "INSERT INTO fichub_urls (fanfic_id, url_type, url) VALUES (?, ?, ?)",
                    params![fanfic_id, url_info.url_type, url_info.url],
                )?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    fn hydrate_urls(&self, fic: &mut Fanfic) -> Result<()> {
        if let Some(id) = fic.id {
            let mut stmt = self.conn.prepare("SELECT url_type, url FROM fichub_urls WHERE fanfic_id = ?")?;
            let url_iter = stmt.query_map([id], |row| {
                Ok(FanficUrl {
                    url_type: row.get(0)?,
                    url: row.get(1)?,
                })
            })?;

            let mut urls = Vec::new();
            for url in url_iter {
                urls.push(url?);
            }
            fic.download_urls = urls;
        }
        Ok(())
    }

    pub fn get_all_fanfics(&self) -> Result<Vec<Fanfic>> {
        let mut stmt = self.conn.prepare("SELECT id, fichub_id, title, author, author_local_id, author_url, chapters, created, description, rated, language, genre, characters, reviews, favs, follows, status, words, fic_last_updated, db_last_updated, source, file_path, file_hash, remote_fic_last_updated, remote_chapters, remote_file_hash, last_checked FROM fichub_metadata")?;
        let fanfic_iter = stmt.query_map([], |row| self.map_fanfic_row(row))?;

        let mut fics = Vec::new();
        for fic_res in fanfic_iter {
            let mut fic = fic_res?;
            self.hydrate_urls(&mut fic)?;
            fics.push(fic);
        }
        Ok(fics)
    }

    pub fn get_groups(&self, mode: &str) -> Result<Vec<(String, i32)>> {
        let column = match mode {
            "author" => "author",
            "fandom" => "genre",
            _ => return Ok(vec![]),
        };
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {}, COUNT(*) FROM fichub_metadata GROUP BY {}",
            column, column
        ))?;
        let group_iter = stmt.query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?
                    .unwrap_or_else(|| "Unknown".to_string()),
                row.get(1)?,
            ))
        })?;

        let mut groups = Vec::new();
        for group in group_iter {
            groups.push(group?);
        }
        Ok(groups)
    }

    pub fn get_fics_by_group(&self, mode: &str, name: &str) -> Result<Vec<Fanfic>> {
        let column = match mode {
            "author" => "author",
            "fandom" => "genre",
            _ => return Ok(vec![]),
        };
        let mut stmt = self.conn.prepare(&format!("SELECT id, fichub_id, title, author, author_local_id, author_url, chapters, created, description, rated, language, genre, characters, reviews, favs, follows, status, words, fic_last_updated, db_last_updated, source, file_path, file_hash, remote_fic_last_updated, remote_chapters, remote_file_hash, last_checked FROM fichub_metadata WHERE {} = ?", column))?;
        let fanfic_iter = stmt.query_map([name], |row| self.map_fanfic_row(row))?;

        let mut fics = Vec::new();
        for fic_res in fanfic_iter {
            let mut fic = fic_res?;
            self.hydrate_urls(&mut fic)?;
            fics.push(fic);
        }
        Ok(fics)
    }

    pub fn delete_fanfic(&self, id: i32) -> Result<()> {
        self.conn
            .execute("DELETE FROM fichub_metadata WHERE id = ?", [id])?;
        Ok(())
    }

    pub fn remove_file_path(&self, id: i32) -> Result<()> {
        self.conn
            .execute("UPDATE fichub_metadata SET file_path = NULL WHERE id = ?", [id])?;
        Ok(())
    }

    pub fn get_fanfic_by_source(&self, source: &str) -> Result<Option<Fanfic>> {
        let mut stmt = self.conn.prepare("SELECT id, fichub_id, title, author, author_local_id, author_url, chapters, created, description, rated, language, genre, characters, reviews, favs, follows, status, words, fic_last_updated, db_last_updated, source, file_path, file_hash, remote_fic_last_updated, remote_chapters, remote_file_hash, last_checked FROM fichub_metadata WHERE source = ?")?;
        let mut fanfic_iter = stmt.query_map([source], |row| self.map_fanfic_row(row))?;

        if let Some(fic_res) = fanfic_iter.next() {
            let mut fic = fic_res?;
            self.hydrate_urls(&mut fic)?;
            Ok(Some(fic))
        } else {
            Ok(None)
        }
    }

    fn map_fanfic_row(&self, row: &rusqlite::Row) -> Result<Fanfic> {
        Ok(Fanfic {
            id: row.get(0)?,
            fichub_id: row.get(1)?,
            title: row.get(2)?,
            author: row.get(3)?,
            author_local_id: row.get(4)?,
            author_url: row.get(5)?,
            chapters: row.get(6)?,
            created: row.get(7)?,
            description: row.get(8)?,
            rated: row.get(9)?,
            language: row.get(10)?,
            genre: row.get(11)?,
            characters: row.get(12)?,
            reviews: row.get(13)?,
            favs: row.get(14)?,
            follows: row.get(15)?,
            status: row.get(16)?,
            words: row.get(17)?,
            fic_last_updated: row.get(18)?,
            db_last_updated: row.get(19)?,
            source: row.get(20)?,
            file_path: row.get(21)?,
            file_hash: row.get(22)?,
            remote_fic_last_updated: row.get(23)?,
            remote_chapters: row.get(24)?,
            remote_file_hash: row.get(25)?,
            last_checked: row.get(26)?,
            download_urls: Vec::new(),
        })
    }
}

pub fn is_checked_today(last_checked: &Option<String>) -> bool {
    if let Some(check_str) = last_checked {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        check_str.starts_with(&today)
    } else {
        false
    }
}

pub fn resolve_from_legacy_db(
    legacy_path: &Path,
    source: &Option<String>,
    title: &Option<String>,
    author: &Option<String>,
) -> Result<Option<Fanfic>> {
    let conn = Connection::open(legacy_path)?;

    // Try source match first
    let mut fic = if let Some(src) = source {
        let mut stmt = conn.prepare("SELECT fichub_id, title, author, chapters, created, description, rated, language, genre, characters, reviews, favorites, follows, status, words, fic_last_updated, db_last_updated, source FROM fichub_metadata WHERE source = ?")?;
        let mut rows = stmt.query_map([src], map_legacy_row)?;
        rows.next().transpose()?
    } else {
        None
    };

    // Fallback to title/author match
    if fic.is_none() {
        if let (Some(t), Some(a)) = (title, author) {
            let mut stmt = conn.prepare("SELECT fichub_id, title, author, chapters, created, description, rated, language, genre, characters, reviews, favorites, follows, status, words, fic_last_updated, db_last_updated, source FROM fichub_metadata WHERE title = ? AND author = ?")?;
            let mut rows = stmt.query_map([t, a], map_legacy_row)?;
            fic = rows.next().transpose()?;
        }
    }

    Ok(fic)
}

fn map_legacy_row(row: &rusqlite::Row) -> Result<Fanfic> {
    Ok(Fanfic {
        id: None,
        fichub_id: row.get(0)?,
        title: row.get(1)?,
        author: row.get(2)?,
        author_local_id: None,
        author_url: None,
        chapters: row.get(3)?,
        created: row.get(4)?,
        description: row.get(5)?,
        rated: row.get(6)?,
        language: row.get(7)?,
        genre: row.get(8)?,
        characters: row.get(9)?,
        reviews: row.get(10)?,
        favs: row.get(11)?,
        follows: row.get(12)?,
        status: row.get(13)?,
        words: row.get(14)?,
        fic_last_updated: row.get(15)?,
        db_last_updated: row.get(16)?,
        source: row.get(17)?,
        ..Default::default()
    })
}
