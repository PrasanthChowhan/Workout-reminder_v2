mod activity;
mod config;
mod migration;
mod recall;
mod recall_archive;

#[cfg(test)]
mod tests;

pub use activity::{
    check_daily_question_answered, get_statistics, increment_sessions_and_advance_level,
    insert_daily_question_response, log_event,
};
pub use config::{
    load_app_config, load_reminder_state, load_settings, load_user_progress, save_app_config,
    save_reminder_state, save_user_progress, update_stretch_meta, update_track_meta,
};
pub use migration::migrate_json_to_db;
pub use recall::{
    export_recall_db_to_json, get_all_recall_variants, get_due_recall_card, get_recall_concepts,
    import_recall_json_to_db, toggle_concept_star, toggle_source_star, update_variant_srs,
};
pub use recall_archive::{
    delete_concept_permanently, delete_variant_permanently, get_archived_recall_concepts,
    set_concept_archived, set_source_archived, set_variant_archived,
};

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::path::Path;
use std::str::FromStr;

pub async fn init_db(app_data_dir: &Path) -> Result<SqlitePool, String> {
    let db_path = app_data_dir.join("workout_data.sqlite");

    // Explicitly Enable Foreign Keys at the connection level
    let connect_options =
        SqliteConnectOptions::from_str(&format!("sqlite://{}", db_path.display()))
            .map_err(|e| e.to_string())?
            .create_if_missing(true)
            .pragma("foreign_keys", "ON");

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(connect_options)
        .await
        .map_err(|e| e.to_string())?;

    crate::db::migrations::run_migrations(&pool).await?;

    Ok(pool)
}
