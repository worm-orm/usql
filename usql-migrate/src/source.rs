use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use futures::TryStreamExt;
use usql_core::Connector;

use crate::{
    loader::MigrationLoader,
    migration::{MigrationInfo, Runner},
};

/// Where a [`Migrator`](crate::Migrator) gets its migrations from.
pub trait MigrationSource<B: Connector> {
    type Migration: Runner<B>;
    type Error;

    /// The migrations, in the order they run. Names must be unique.
    fn migrations<'a>(
        &'a self,
    ) -> impl Future<Output = Result<Vec<MigrationInfo<Self::Migration>>, Self::Error>> + Send + 'a;
}

/// Reads migrations from a folder, sorted by path. Each entry the loader
/// accepts is a migration, named by its file stem.
#[derive(Debug, Clone)]
pub struct FsSource<L> {
    path: PathBuf,
    loader: L,
}

impl<L> FsSource<L> {
    pub fn new(loader: L, path: impl Into<PathBuf>) -> FsSource<L> {
        FsSource {
            path: path.into(),
            loader,
        }
    }

    /// The folder migrations are read from.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl<B, L> MigrationSource<B> for FsSource<L>
where
    B: Connector,
    L: MigrationLoader<B> + Sync,
    L::Migration: Send,
    L::Error: Into<Box<dyn core::error::Error + Send + Sync>>,
{
    type Migration = L::Migration;
    type Error = Box<dyn core::error::Error + Send + Sync>;

    fn migrations<'a>(
        &'a self,
    ) -> impl Future<Output = Result<Vec<MigrationInfo<Self::Migration>>, Self::Error>> + Send + 'a
    {
        async move {
            let readdir = tokio::fs::read_dir(&self.path).await?;

            let mut paths = tokio_stream::wrappers::ReadDirStream::new(readdir)
                .map_ok(|m| m.path())
                .try_collect::<Vec<_>>()
                .await?;

            paths.sort();

            let mut migrations = Vec::with_capacity(paths.len());
            let mut seen = HashSet::new();

            for path in paths {
                if !self.loader.can_load(&path).await {
                    continue;
                }

                let name = path.file_stem().unwrap().to_string_lossy().to_string();

                // Checked before loading, so a duplicate is reported over an
                // error in its content.
                if !seen.insert(name.clone()) {
                    return Err(format!("Migration '{}' already found", name).into());
                }

                let runner = self.loader.load(&path).await.map_err(Into::into)?;

                migrations.push(MigrationInfo { name, runner });
            }

            Ok(migrations)
        }
    }
}
