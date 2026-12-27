#[cfg(feature = "fs")]
use std::path::{Path, PathBuf};

#[cfg(feature = "fs")]
use usql_core::Pool;
use usql_core::{Connection, Connector, Executor};
use usql_migrate::{Exec, MigrationInfo, MigrationSource, Migrator, Runner};
#[cfg(feature = "fs")]
use usql_migrate::{FsSource, MigrationLoader};
use usql_sqlite::{Sqlite, SqliteOptions};

const FIRST: &str = "CREATE TABLE migrated(id INTEGER)";
const SECOND: &str = "INSERT INTO migrated VALUES (1)";

struct Sql(String);

impl<B: Connector + 'static> Runner<B> for Sql
where
    for<'a> <B::Connection as Connection>::Transaction<'a>: Send + Sync,
{
    type Error = B::Error;

    async fn up<'a>(&'a self, executor: &'a Exec<'_, B>) -> Result<(), Self::Error> {
        executor.exec_batch(&self.0).await
    }

    async fn down<'a>(&'a self, _executor: &'a Exec<'_, B>) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// Migrations compiled into the binary, as (name, SQL).
struct Embedded(&'static [(&'static str, &'static str)]);

impl<B: Connector + 'static> MigrationSource<B> for Embedded
where
    for<'a> <B::Connection as Connection>::Transaction<'a>: Send + Sync,
{
    type Migration = Sql;
    type Error = std::io::Error;

    async fn migrations(&self) -> Result<Vec<MigrationInfo<Sql>>, Self::Error> {
        Ok(self
            .0
            .iter()
            .map(|(name, sql)| MigrationInfo {
                name: name.to_string(),
                runner: Sql(sql.to_string()),
            })
            .collect())
    }
}

/// Loads `.sql` and `.txt` files.
#[cfg(feature = "fs")]
struct Files;

#[cfg(feature = "fs")]
impl<B: Connector + 'static> MigrationLoader<B> for Files
where
    for<'a> <B::Connection as Connection>::Transaction<'a>: Send + Sync,
{
    type Migration = Sql;
    type Error = std::io::Error;

    async fn can_load<'a>(&'a self, path: &'a Path) -> bool {
        path.extension()
            .is_some_and(|ext| ext == "sql" || ext == "txt")
    }

    async fn load<'a>(&'a self, path: &'a Path) -> Result<Sql, Self::Error> {
        std::fs::read_to_string(path).map(Sql)
    }
}

/// A folder of files, removed when dropped.
#[cfg(feature = "fs")]
struct Folder(PathBuf);

#[cfg(feature = "fs")]
impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Folder {
        let path = std::env::temp_dir().join(format!("usql-migrate-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        for (name, content) in files {
            std::fs::write(path.join(name), content).unwrap();
        }
        Folder(path)
    }
}

#[cfg(feature = "fs")]
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn pool() -> <Sqlite as Connector>::Pool {
    Sqlite::create_pool(SqliteOptions::default()).await.unwrap()
}

async fn names<S>(migrator: &Migrator<Sqlite, S>) -> Vec<(String, bool)>
where
    S: MigrationSource<Sqlite>,
    <S::Migration as Runner<Sqlite>>::Error: Into<Box<dyn core::error::Error + Send + Sync>>,
    S::Error: Into<Box<dyn core::error::Error + Send + Sync>>,
{
    migrator
        .list_migrations()
        .await
        .unwrap()
        .into_iter()
        .map(|m| (m.name, m.applied.is_some()))
        .collect()
}

#[tokio::test]
async fn runs_a_custom_source_in_its_order() {
    // Not sorted by name: the order is the source's.
    let source = Embedded(&[("b_first", FIRST), ("a_second", SECOND)]);
    let migrator = Migrator::<Sqlite, _>::new(pool().await, source, "migrations".to_string());

    assert_eq!(
        names(&migrator).await,
        [
            ("b_first".to_string(), false),
            ("a_second".to_string(), false)
        ]
    );
    assert!(migrator.migrate_all().await.unwrap());
    assert!(!migrator.migrate_all().await.unwrap());
    assert_eq!(
        names(&migrator).await,
        [
            ("b_first".to_string(), true),
            ("a_second".to_string(), true)
        ]
    );
}

#[tokio::test]
async fn rejects_duplicate_names_from_any_source() {
    let source = Embedded(&[("same", FIRST), ("same", SECOND)]);
    let migrator = Migrator::<Sqlite, _>::new(pool().await, source, "migrations".to_string());

    let err = migrator.migrate_all().await.unwrap_err();
    assert_eq!(err.to_string(), "Load: Migration 'same' already found");
}

#[cfg(feature = "fs")]
#[tokio::test]
async fn reads_a_folder_sorted_and_filtered() {
    let folder = Folder::new(
        "sorted",
        &[
            ("2_second.sql", SECOND),
            ("1_first.sql", FIRST),
            ("README.md", "no"),
        ],
    );
    let pool = pool().await;
    let migrator =
        Migrator::<Sqlite, _>::from_path(pool.clone(), Files, &folder.0, "migrations".to_string());

    assert_eq!(migrator.source().path(), folder.0);
    assert!(migrator.migrate_all().await.unwrap());
    assert_eq!(
        names(&migrator).await,
        [
            ("1_first".to_string(), true),
            ("2_second".to_string(), true)
        ]
    );

    // The SQL ran: the table is there.
    let conn = pool.get().await.unwrap();
    conn.exec_batch("INSERT INTO migrated VALUES (2)")
        .await
        .unwrap();
}

#[cfg(feature = "fs")]
#[tokio::test]
async fn folder_rejects_duplicate_stems_and_a_missing_folder() {
    let folder = Folder::new(
        "duplicate",
        &[("1_first.sql", FIRST), ("1_first.txt", FIRST)],
    );
    let source = FsSource::new(Files, &folder.0);
    let err = MigrationSource::<Sqlite>::migrations(&source)
        .await
        .err()
        .unwrap();
    assert_eq!(err.to_string(), "Migration '1_first' already found");

    let source = FsSource::new(Files, folder.0.join("missing"));
    assert!(
        MigrationSource::<Sqlite>::migrations(&source)
            .await
            .is_err()
    );
}
