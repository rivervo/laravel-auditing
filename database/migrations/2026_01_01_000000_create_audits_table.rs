use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("audits", |table| {
            table.big_increments("id");
            table.string("user_type").nullable();
            table.big_integer("user_id").unsigned().nullable();
            table.string("event");
            table.morphs("auditable");
            table.text("old_values").nullable();
            table.text("new_values").nullable();
            table.text("url").nullable();
            table.ip_address("ip_address").nullable();
            table.string("user_agent").length(1023).nullable();
            table.string("tags").nullable();
            table.timestamps();
            table.index(["user_id", "user_type"]);
        })
        .await
}
