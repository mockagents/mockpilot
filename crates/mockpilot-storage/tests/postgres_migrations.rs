#![cfg(feature = "postgres")]

use mockpilot_core::stub::StubMapping;
use mockpilot_storage::postgres::create_postgres_storage;
use sqlx::postgres::PgPoolOptions;

/// Run explicitly against an owned disposable database:
/// MOCKPILOT_TEST_POSTGRES_URL=... cargo test -p mockpilot-storage --features postgres
///     --test postgres_migrations -- --ignored
#[tokio::test]
#[ignore = "requires disposable PostgreSQL and MOCKPILOT_TEST_POSTGRES_URL"]
async fn migrations_create_all_tables_and_reopen_without_losing_stubs() {
    let url = std::env::var("MOCKPILOT_TEST_POSTGRES_URL")
        .expect("Set MOCKPILOT_TEST_POSTGRES_URL to an owned disposable PostgreSQL database");
    let storage = create_postgres_storage(&url)
        .await
        .expect("Fresh PostgreSQL migrations must accept all DDL statements");
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    let tables: Vec<(String,)> = sqlx::query_as(
        "SELECT tablename FROM pg_tables WHERE schemaname = current_schema() AND tablename IN \
         ('stubs', 'journal', 'scenarios', 'contracts', 'sse_stubs', 'websocket_stubs', 'graphql_stubs', 'grpc_stubs')",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        tables.len(),
        8,
        "Every storage adapter needs its migrated table"
    );
    let id = uuid::Uuid::new_v4();
    let stub: StubMapping = serde_json::from_value(serde_json::json!({
        "id": id,
        "name": "migration-reopen-regression",
        "request": {"method": "GET", "url": {"type": "UrlPath", "value": format!("/migration/{id}")}},
        "response": {"status": 201, "body": {"type": "Json", "value": {"persisted": true}}}
    })).unwrap();
    storage.stubs.insert(&stub).await.unwrap();
    drop(storage);
    let reopened = create_postgres_storage(&url)
        .await
        .expect("Migrations must also be idempotent on existing databases");
    let restored = reopened
        .stubs
        .get(&id)
        .await
        .unwrap()
        .expect("Stored stub survives reopening");
    assert_eq!(restored.id, id);
    assert_eq!(restored.response.status, 201);
    assert_eq!(
        serde_json::to_value(restored.response.body).unwrap(),
        serde_json::to_value(&stub.response.body).unwrap()
    );
    // PostgreSQL cannot store NUL in a text column. Force a genuine later
    // statement error after inserting a new row and replacing an existing row
    // inside the same transaction. Both earlier writes must roll back.
    let mut first = stub.clone();
    first.id = uuid::Uuid::new_v4();
    let mut replacement = stub.clone();
    replacement.response.status = 202;
    let mut invalid = stub.clone();
    invalid.id = uuid::Uuid::new_v4();
    invalid.name = Some("invalid\0postgres-text".into());
    let first_id = first.id;
    let invalid_id = invalid.id;
    assert!(reopened
        .stubs
        .insert_batch(&[first, replacement, invalid])
        .await
        .is_err());
    assert!(reopened.stubs.get(&first_id).await.unwrap().is_none());
    assert!(reopened.stubs.get(&invalid_id).await.unwrap().is_none());
    let unchanged = reopened.stubs.get(&id).await.unwrap().unwrap();
    assert_eq!(unchanged.response.status, 201);

    // Remove only this test's generated row; never reset a supplied database.
    assert!(reopened.stubs.delete(&id).await.unwrap());
    pool.close().await;
}
