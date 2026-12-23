//! Vectors against sqlite-vec: `cargo test -p usql-sqlite --features vector`
#![cfg(feature = "vector")]

use futures::TryStreamExt;
use usql_core::{ColumnIndex, Connector, Executor, Pool, Row};
use usql_sqlite::{Sqlite, SqliteConn, SqliteOptions, SqliteRow};
use usql_value::{Type, Value};

async fn open() -> SqliteConn {
    usql_sqlite::init_vector();
    let pool = Sqlite::create_pool(SqliteOptions::default()).await.unwrap();
    pool.get().await.unwrap()
}

async fn query(conn: &SqliteConn, sql: &str, params: Vec<Value>) -> Vec<SqliteRow> {
    let mut stmt = conn.prepare(sql).await.unwrap();
    let params = params.into_iter().map(Into::into).collect();
    conn.query(&mut stmt, params).try_collect().await.unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn vectors_are_float32_blobs() {
    let conn = open().await;
    let a = Value::Vector(vec![1.0, 2.0, 3.0]);
    let b = Value::Vector(vec![1.0, 2.0, 5.0]);

    let rows = query(
        &conn,
        "SELECT ?1, vec_length(?1), vec_distance_l2(?1, ?2), vec_to_json(?1)",
        vec![a.clone(), b],
    )
    .await;
    let row = &rows[0];
    // A vector comes back as a blob, and reads as a vector by its type
    assert!(matches!(
        Row::get(row, ColumnIndex::Index(0)).unwrap().to_owned(),
        Value::ByteArray(_)
    ));
    assert_eq!(
        row.get_typed(ColumnIndex::Index(0), Type::Vector)
            .unwrap()
            .to_owned(),
        a
    );
    assert_eq!(
        Row::get(row, ColumnIndex::Index(1)).unwrap().to_owned(),
        Value::BigInt(3)
    );
    assert_eq!(
        Row::get(row, ColumnIndex::Index(2)).unwrap().to_owned(),
        Value::Double(2.0.into())
    );
    // sqlite-vec's JSON text reads as a vector too
    assert_eq!(
        row.get_typed(ColumnIndex::Index(3), Type::Vector)
            .unwrap()
            .to_owned(),
        a
    );
}

#[tokio::test(flavor = "current_thread")]
async fn vec0_round_trip() {
    let conn = open().await;
    conn.exec_batch(
        "CREATE VIRTUAL TABLE items USING vec0(embedding float[3] distance_metric=cosine)",
    )
    .await
    .unwrap();

    let mut stmt = conn
        .prepare("INSERT INTO items(rowid, embedding) VALUES (?, ?)")
        .await
        .unwrap();
    for (id, vector) in [
        (1i64, vec![1.0, 0.0, 0.0]),
        (2, vec![0.0, 1.0, 0.0]),
        (3, vec![0.9, 0.1, 0.0]),
    ] {
        conn.exec(
            &mut stmt,
            vec![Value::BigInt(id).into(), Value::Vector(vector).into()],
        )
        .await
        .unwrap();
    }

    let rows = query(
        &conn,
        "SELECT rowid, embedding FROM items WHERE embedding MATCH ? AND k = 2 ORDER BY distance",
        vec![Value::Vector(vec![1.0, 0.0, 0.0])],
    )
    .await;
    let ids = rows
        .iter()
        .map(|row| Row::get(row, ColumnIndex::Index(0)).unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(ids, vec![Value::BigInt(1), Value::BigInt(3)]);
    assert_eq!(
        rows[1]
            .get_typed(ColumnIndex::Index(1), Type::Vector)
            .unwrap()
            .to_owned(),
        Value::Vector(vec![0.9, 0.1, 0.0])
    );
}

#[tokio::test(flavor = "current_thread")]
async fn invalid_blobs_are_an_error() {
    let conn = open().await;
    let rows = query(&conn, "SELECT x'010203', 1", vec![]).await;
    assert!(
        rows[0]
            .get_typed(ColumnIndex::Index(0), Type::Vector)
            .is_err()
    );
    assert!(
        rows[0]
            .get_typed(ColumnIndex::Index(1), Type::Vector)
            .is_err()
    );
}
