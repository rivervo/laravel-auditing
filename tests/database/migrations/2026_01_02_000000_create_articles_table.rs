use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("articles", |table| {
            table.increments("id");
            table.string("title");
            table.text("content");
            table.boolean("published").default(false);
            table.timestamp("reviewed_at").nullable();
            table.timestamps();
        })
        .await
}
