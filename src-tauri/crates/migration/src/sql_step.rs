use super::DataStep;
use sea_orm_migration::prelude::*;

/// A migration that runs one SQL script, then the data rewrite it needs, if any.
pub struct SqlStep {
    pub name: &'static str,
    pub sql: &'static str,
    pub data: Option<DataStep>,
}

impl MigrationName for SqlStep {
    fn name(&self) -> &str {
        self.name
    }
}

#[async_trait::async_trait]
impl MigrationTrait for SqlStep {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared(self.sql).await?;
        if let Some(data) = self.data {
            data.run(db).await?;
        }
        Ok(())
    }
}
