use usql_core::Connector;

use crate::migration::{MigrationInfo, Runner};

/// Where a [`Migrator`](crate::Migrator) gets its migrations from.
pub trait MigrationSource<B: Connector> {
    type Migration: Runner<B>;
    type Error;

    /// The migrations, in the order they run. Names must be unique.
    fn migrations<'a>(
        &'a self,
    ) -> impl Future<Output = Result<Vec<MigrationInfo<Self::Migration>>, Self::Error>> + Send + 'a;
}
