use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("paytr_payments", |table| {
            table.id();
            // The order id; the unique index is what makes callback processing idempotent.
            table.string("merchant_oid").length(64).unique();
            // success or failed, from the first verified callback.
            table.string("status").length(16);
            // The amount collected, in minor units (may exceed payment_amount with instalments).
            table.big_integer("total_amount");
            // The amount sent to get-token, in minor units, when PayTR sent it.
            table.big_integer("payment_amount").nullable();
            table.string("currency").length(8).nullable();
            table.string("payment_type").length(16).nullable();
            table.boolean("test_mode").default(false);
            table.string("failed_reason_code").length(8).nullable();
            table.text("failed_reason_msg").nullable();
            // When the callback was processed and the event fired.
            table.timestamp("processed_at");
            table.timestamps();
        })
        .await
}
