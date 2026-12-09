use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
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
