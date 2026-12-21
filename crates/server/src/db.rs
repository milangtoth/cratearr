//! SQLite pool: WAL, NORMAL sync, FK enforcement, embedded migrations.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::Context;
use sqlx::{
    Connection, SqliteConnection,
    migrate::Migrator,
    sqlite::{
        SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous,
    },
};

const DB_FILE: &str = "cratearr.db";

pub async fn connect(data_dir: &Path) -> anyhow::Result<SqlitePool> {
    tokio::fs::create_dir_all(data_dir).await?;
    let opts = SqliteConnectOptions::new()
        .filename(data_dir.join(DB_FILE))
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(opts)
        .await?;
    migrator().run(&pool).await?;
    Ok(pool)
}

/// Writes a consistent copy of the database to `dest`, also while the server is
/// running. An existing backup is replaced only once the new one is complete.
pub async fn backup(data_dir: &Path, dest: &Path) -> anyhow::Result<()> {
    let source = data_dir.join(DB_FILE);
    let live = source
        .canonicalize()
        .with_context(|| format!("no database at {}", source.display()))?;
    anyhow::ensure!(
        dest.canonicalize().ok().as_ref() != Some(&live),
        "the backup file must not be the live database"
    );
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    // `VACUUM INTO` refuses to overwrite, so clear what an interrupted run left.
    let mut partial = dest.as_os_str().to_owned();
    partial.push(".partial");
    let partial = PathBuf::from(partial);
    if partial.exists() {
        tokio::fs::remove_file(&partial).await?;
    }

    let opts = SqliteConnectOptions::new()
        .filename(&source)
        .busy_timeout(Duration::from_secs(5));
    let mut conn = SqliteConnection::connect_with(&opts).await?;
    let target = partial.to_str().context("the path must be valid UTF-8")?;
    sqlx::query("VACUUM INTO ?")
        .bind(target)
        .execute(&mut conn)
        .await?;
    conn.close().await?;

    // SQLite does not flush the copy to disk itself.
    tokio::fs::File::open(&partial).await?.sync_all().await?;
    tokio::fs::rename(&partial, dest).await?;
    Ok(())
}

/// Migrations only ever add (see CONTRIBUTING.md), so an older image can run on
/// a newer database. Without `ignore_missing`, SQLx would refuse to start when
/// it finds a migration this build does not know.
fn migrator() -> Migrator {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.set_ignore_missing(true);
    migrator
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn backs_up_a_database_in_use_and_replaces_the_old_copy() {
        let dir = tempfile::tempdir().unwrap();
        let pool = connect(dir.path()).await.unwrap();
        sqlx::query("CREATE TABLE t (n INTEGER)")
            .execute(&pool)
            .await
            .unwrap();
        let copy_dir = dir.path().join("backup");
        let dest = copy_dir.join(DB_FILE);

        for expected in 1..=2_i64 {
            sqlx::query("INSERT INTO t VALUES (1)")
                .execute(&pool)
                .await
                .unwrap();
            backup(dir.path(), &dest).await.unwrap();
            let copy = connect(&copy_dir).await.unwrap();
            let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM t")
                .fetch_one(&copy)
                .await
                .unwrap();
            assert_eq!(rows, expected);
            copy.close().await;
        }
    }

    #[tokio::test]
    async fn backup_refuses_the_live_database_as_target() {
        let dir = tempfile::tempdir().unwrap();
        connect(dir.path()).await.unwrap().close().await;
        assert!(backup(dir.path(), &dir.path().join(DB_FILE)).await.is_err());
    }

    #[tokio::test]
    async fn starts_on_a_database_from_a_newer_version() {
        let dir = tempfile::tempdir().unwrap();
        let pool = connect(dir.path()).await.unwrap();
        sqlx::query(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
             VALUES (9999, 'from the future', TRUE, x'00', 0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        pool.close().await;

        connect(dir.path())
            .await
            .expect("rollback by one version must start");
    }
}
