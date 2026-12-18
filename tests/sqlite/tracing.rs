use futures::TryStreamExt;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Row};
use tracing::{info_span, Instrument, Span};

// The worker task must not leave the caller's span entered while it is suspended, or every task
// polled on the same thread in the meantime runs inside that span. tracing-subscriber 0.3.21+
// panics on this ("tried to clone a span ... that already closed") once the span closes.
#[tokio::test(flavor = "current_thread")]
async fn worker_does_not_leak_caller_span() -> anyhow::Result<()> {
    let _subscriber = tracing::subscriber::set_default(tracing_subscriber::registry());

    // A row buffer of 1 makes the worker suspend on sending the second row.
    let mut conn = SqliteConnectOptions::new()
        .in_memory(true)
        .row_buffer_size(1)
        .connect()
        .await?;

    let mut rows = sqlx::query(
        "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 10) SELECT x FROM c",
    )
    .fetch(&mut conn);

    let first = rows.try_next().instrument(info_span!("query")).await?;
    assert_eq!(first.map(|row| row.get::<i64, _>(0)), Some(1));
    tokio::task::yield_now().await;

    assert!(
        Span::current().is_none(),
        "worker left the caller's span entered: {:?}",
        Span::current().metadata().map(|m| m.name())
    );

    drop(rows);
    Ok(())
}
