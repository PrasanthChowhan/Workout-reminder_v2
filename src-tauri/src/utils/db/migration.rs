use crate::core::models::AppConfig;
use sqlx::SqlitePool;
use std::fs;
use std::path::PathBuf;

pub async fn migrate_json_to_db(pool: &SqlitePool, config_path: &PathBuf) -> Result<(), String> {
    if !config_path.exists() {
        return Ok(());
    }

    let data = fs::read_to_string(config_path).map_err(|e| e.to_string())?;
    let mut config: AppConfig = serde_json::from_str(&data).map_err(|e| e.to_string())?;
    config.populate_levels();

    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;

    // Check if settings already migrated to avoid duplicate logic
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM settings")
        .fetch_one(&mut *tx)
        .await
        .unwrap_or(0);

    if count == 0 {
        sqlx::query(
            "INSERT INTO settings (id, micro_break_interval_mins, active_break_interval_mins, micro_break_duration_secs, active_break_duration_secs, run_at_start, daily_prompt, daily_prompt_enabled, micro_break_enabled, day_start_time)
             VALUES (1, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(config.settings.micro_break_interval_mins as i64)
        .bind(config.settings.active_break_interval_mins as i64)
        .bind(config.settings.micro_break_duration_secs as i64)
        .bind(config.settings.active_break_duration_secs as i64)
        .bind(if config.settings.run_at_start { 1 } else { 0 })
        .bind(&config.settings.daily_prompt)
        .bind(if config.settings.daily_prompt_enabled { 1 } else { 0 })
        .bind(if config.settings.micro_break_enabled { 1 } else { 0 })
        .bind(config.settings.day_start_time as i64)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

        // 3. Reflection Prompts
        let prompts: Vec<String> = config.reflection_prompts;
        for chunk in prompts.chunks(900) {
            if chunk.is_empty() {
                continue;
            }
            let mut query =
                String::from("INSERT OR IGNORE INTO reflection_prompts (prompt) VALUES ");
            for (i, _) in chunk.iter().enumerate() {
                if i > 0 {
                    query.push_str(", (?)");
                } else {
                    query.push_str("(?)");
                }
            }
            let mut q = sqlx::query(&query);
            for prompt in chunk {
                q = q.bind(prompt);
            }
            q.execute(&mut *tx).await.map_err(|e| e.to_string())?;
        }

        // 4. Stretches
        if !config.stretches.is_empty() {
            let chunk_size = 999 / 12;
            for chunk in config.stretches.chunks(chunk_size) {
                let mut query_builder: sqlx::QueryBuilder<sqlx::Sqlite> = sqlx::QueryBuilder::new(
                    "INSERT OR REPLACE INTO stretches (name, description, duration_secs, difficulty_level, sets, reps, video_url, image_url, is_unilateral, equipment, rest_secs, metadata) "
                );

                query_builder.push_values(chunk, |mut b, stretch| {
                    let equipment_str = serde_json::to_string(&stretch.equipment)
                        .unwrap_or_else(|_| "[]".to_string());
                    let metadata_str = stretch
                        .metadata
                        .as_ref()
                        .map(|m| serde_json::to_string(m).unwrap_or_default());
                    b.push_bind(stretch.name.clone())
                        .push_bind(stretch.description.clone())
                        .push_bind(stretch.duration_secs as i64)
                        .push_bind(stretch.difficulty_level.clone())
                        .push_bind(stretch.sets as i64)
                        .push_bind(stretch.reps.clone())
                        .push_bind(stretch.video_url.clone())
                        .push_bind(stretch.image_url.clone())
                        .push_bind(if stretch.is_unilateral { 1 } else { 0 })
                        .push_bind(equipment_str)
                        .push_bind(stretch.rest_secs as i64)
                        .push_bind(metadata_str);
                });

                let query = query_builder.build();
                query.execute(&mut *tx).await.map_err(|e| e.to_string())?;
            }
        }

        // 5. Tracks, Levels, Custom Exercises
        for track in config.tracks {
            let metadata_str = track
                .metadata
                .as_ref()
                .map(|m| serde_json::to_string(m).unwrap_or_default());
            sqlx::query(
                "INSERT OR REPLACE INTO physical_tracks (id, name, description, metadata)
                 VALUES (?, ?, ?, ?)",
            )
            .bind(&track.id)
            .bind(&track.name)
            .bind(&track.description)
            .bind(metadata_str)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

            for level in track.levels {
                let equipment_str =
                    serde_json::to_string(&level.equipment).unwrap_or_else(|_| "[]".to_string());
                sqlx::query(
                    "INSERT OR REPLACE INTO levels (track_id, level_number, title, description, target_duration_secs, video_url, image_url, is_unilateral, equipment, rest_secs, reps, sets)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
                )
                .bind(&track.id)
                .bind(level.level_number as i64)
                .bind(&level.title)
                .bind(&level.description)
                .bind(level.target_duration_secs as i64)
                .bind(&level.video_url)
                .bind(&level.image_url)
                .bind(if level.is_unilateral { 1 } else { 0 })
                .bind(equipment_str)
                .bind(level.rest_secs as i64)
                .bind(&level.reps)
                .bind(level.sets.map(|s| s as i64))
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            }

            if let Some(exercises) = track.exercises {
                for ex in exercises {
                    let target_muscles_str = serde_json::to_string(&ex.target_muscles)
                        .unwrap_or_else(|_| "[]".to_string());
                    let muscle_groups_str = serde_json::to_string(&ex.muscle_groups)
                        .unwrap_or_else(|_| "[]".to_string());
                    let equipment_str =
                        serde_json::to_string(&ex.equipment).unwrap_or_else(|_| "[]".to_string());
                    sqlx::query(
                        "INSERT OR REPLACE INTO custom_exercises (track_id, name, description, category, target_muscles, muscle_groups, difficulty, duration_secs, sets, reps, reps_min, reps_max, video_url, image_url, is_unilateral, equipment, rest_secs)
                         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
                    )
                    .bind(&track.id)
                    .bind(&ex.name)
                    .bind(&ex.description)
                    .bind(&ex.category)
                    .bind(target_muscles_str)
                    .bind(muscle_groups_str)
                    .bind(&ex.difficulty)
                    .bind(ex.duration_secs as i64)
                    .bind(ex.sets as i64)
                    .bind(&ex.reps)
                    .bind(ex.reps_min.map(|r| r as i64))
                    .bind(ex.reps_max.map(|r| r as i64))
                    .bind(&ex.video_url)
                    .bind(&ex.image_url)
                    .bind(if ex.is_unilateral { 1 } else { 0 })
                    .bind(equipment_str)
                    .bind(ex.rest_secs as i64)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
                }
            }
        }

        // 6. User Progress
        sqlx::query(
            "INSERT INTO user_progress (id, active_track_id, current_level_number, onboarding_tier, completed_sessions_count, last_completed_at, level_started_at)
             VALUES (1, ?, ?, ?, ?, ?, ?)"
        )
        .bind(&config.user_progress.active_track_id)
        .bind(config.user_progress.current_level_number.map(|l| l as i64))
        .bind(&config.user_progress.onboarding_tier)
        .bind(config.user_progress.completed_sessions_count as i64)
        .bind(&config.user_progress.last_completed_at)
        .bind(&config.user_progress.level_started_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    }

    tx.commit().await.map_err(|e| e.to_string())?;

    // Rename config.json to config.json.bak
    let mut bak_path = config_path.clone();
    bak_path.set_extension("json.bak");
    if let Err(e) = fs::rename(config_path, &bak_path) {
        eprintln!("Failed to rename config file: {}", e);
    }

    Ok(())
}
