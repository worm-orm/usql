mod data;
mod error;
mod exec;
#[cfg(feature = "fs")]
mod fs_source;
mod loader;
mod migration;
mod migrator;
mod source;

#[cfg(feature = "sql")]
pub mod sql;

pub use self::{
    error::Error,
    exec::Exec,
    loader::MigrationLoader,
    migration::{Migration, MigrationInfo, Runner},
    migrator::Migrator,
    source::MigrationSource,
};

#[cfg(feature = "fs")]
pub use self::fs_source::FsSource;
