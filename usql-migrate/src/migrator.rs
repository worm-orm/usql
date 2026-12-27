use std::collections::HashSet;
#[cfg(feature = "fs")]
use std::path::PathBuf;

// use usql::{
//     Conn, Error,
//     core::{Connection, Connector, Executor},
//     value::chrono::Utc,
// };

use chrono::Utc;
use usql_core::{Connection, Connector, Executor, Pool, Transaction};

#[cfg(feature = "fs")]
use crate::fs_source::FsSource;
#[cfg(feature = "fs")]
use crate::loader::MigrationLoader;
use crate::{
    data::{Entry, ensure_table, get_entry, insert_migration, list_entries},
    error::Error,
    exec::Exec,
    migration::{Migration, MigrationInfo, Runner},
    source::MigrationSource,
};

/// Runs the migrations of a [`MigrationSource`], and records the ones it has
/// run in a table.
pub struct Migrator<B, S>
where
    B: Connector,
{
    pool: B::Pool,
    source: S,
    table_name: String,
}

#[cfg(feature = "fs")]
impl<B, L> Migrator<B, FsSource<L>>
where
    B: Connector,
    L: MigrationLoader<B>,
{
    /// A migrator over the migrations in the folder at `path`, read with
    /// `loader`.
    pub fn from_path(
        pool: B::Pool,
        loader: L,
        path: impl Into<PathBuf>,
        table_name: String,
    ) -> Migrator<B, FsSource<L>> {
        Migrator {
            pool,
            source: FsSource::new(loader, path),
            table_name,
        }
    }
}

impl<B, S> Migrator<B, S>
where
    B: Connector + 'static,
    B::Error: Into<Box<dyn core::error::Error + Send + Sync>>
        + core::error::Error
        + Send
        + Sync
        + 'static,
    B::Connection: Send,
    for<'b> <B::Connection as Connection>::Transaction<'b>: Send + Sync,
    S: MigrationSource<B>,
    <S::Migration as Runner<B>>::Error: Into<Box<dyn core::error::Error + Send + Sync>>,
    S::Error: Into<Box<dyn core::error::Error + Send + Sync>>,
{
    pub fn new(pool: B::Pool, source: S, table_name: String) -> Migrator<B, S> {
        Migrator {
            pool,
            source,
            table_name,
        }
    }

    pub fn source(&self) -> &S {
        &self.source
    }

    pub async fn has_migrations(&self) -> Result<bool, Error<B>> {
        let migrations = self.load_migrations().await?;
        let conn = self.pool.get().await.map_err(Error::Connector)?;
        let entries = self.load_entries(&conn).await?;
        let ret = if entries.len() > migrations.len() {
            false
        } else if entries.len() == migrations.len() {
            false
        } else {
            true
        };

        Ok(ret)
    }

    pub async fn list_migrations(&self) -> Result<Vec<Migration<S::Migration>>, Error<B>> {
        let conn = self.pool.get().await.map_err(Error::Connector)?;

        ensure_table(&conn, &self.table_name).await?;

        let info = self.load_migrations().await?;

        let mut output = Vec::with_capacity(info.len());
        for info in info {
            let entry = get_entry(&conn, &self.table_name, &info.name).await?;
            output.push(Migration {
                name: info.name,
                runner: info.runner,
                applied: entry.map(|m| m.date),
            });
        }

        Ok(output)
    }

    pub async fn migrate(&self) -> Result<bool, Error<B>> {
        let migrations = self.load_migrations().await?;
        let mut conn = self.pool.get().await.map_err(Error::Connector)?;
        let ret = self.migration_one(&mut conn, &migrations).await?;
        Ok(ret)
    }

    pub async fn migrate_all(&self) -> Result<bool, Error<B>> {
        let migrations = self.load_migrations().await?;
        let mut conn = self.pool.get().await.map_err(Error::Connector)?;
        let mut ret = false;
        loop {
            if !self.migration_one(&mut conn, &migrations).await? {
                break;
            }
            ret = true;
        }

        Ok(ret)
    }
}

impl<B, S> Migrator<B, S>
where
    B: Connector + 'static,
    B::Statement: 'static,
    S: MigrationSource<B>,
    <S::Migration as Runner<B>>::Error: Into<Box<dyn core::error::Error + Send + Sync>>,
    B::Connection: Send,
    B::Error: Into<Box<dyn core::error::Error + Send + Sync>>
        + core::error::Error
        + Send
        + Sync
        + 'static,
    for<'b> <B::Connection as Connection>::Transaction<'b>: Send + Sync,
    S::Error: Into<Box<dyn core::error::Error + Send + Sync>>,
{
    async fn migration_one(
        &self,
        conn: &mut B::Connection,
        migrations: &Vec<MigrationInfo<S::Migration>>,
    ) -> Result<bool, Error<B>> {
        let trans = conn.begin().await.map_err(Error::Connector)?;

        let entries = self.load_entries(&trans).await?;

        if entries.len() > migrations.len() {
            panic!("Invalid state")
        } else if entries.len() == migrations.len() {
            return Ok(false);
        }

        for (entry, migration) in entries.iter().zip(migrations.iter().take(entries.len())) {
            if entry.name != migration.name {
                panic!("invalid state")
            }
        }

        let migration = &migrations[entries.len()];

        let exec = Exec::new(trans);

        migration.runner.up(&exec).await.map_err(Error::load)?;

        insert_migration(
            &exec,
            &self.table_name,
            &migration.name,
            Utc::now().naive_utc(),
        )
        .await?;

        exec.conn.commit().await.map_err(Error::Connector)?;

        Ok(true)
    }

    async fn load_migrations(&self) -> Result<Vec<MigrationInfo<S::Migration>>, Error<B>> {
        let migrations = self.source.migrations().await.map_err(Error::load)?;

        let mut seen = HashSet::with_capacity(migrations.len());
        for migration in &migrations {
            if !seen.insert(migration.name.as_str()) {
                return Err(Error::load(format!(
                    "Migration '{}' already found",
                    migration.name
                )));
            }
        }

        Ok(migrations)
    }

    async fn load_entries<E>(&self, conn: &E) -> Result<Vec<Entry>, Error<B>>
    where
        E: Executor<Connector = B>,
        <E::Connector as Connector>::Error: core::error::Error + Send + Sync + 'static,
    {
        // TODO: Fix this
        ensure_table(conn, &self.table_name).await?;
        list_entries(conn, &self.table_name).await
    }
}
