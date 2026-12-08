use crate::core::models::{
    AppConfig, CustomExercise, Level, PhysicalTrack, ReminderState, Settings, Stretch, UserProgress,
};
use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{Row, SqlitePool};

pub async fn load_settings(pool: &SqlitePool) -> Result<Settings, String> {
    let row = sqlx::query("SELECT micro_break_interval_mins, active_break_interval_mins, micro_break_duration_secs, active_break_duration_secs, run_at_start, daily_prompt, daily_prompt_enabled, micro_break_enabled, day_start_time FROM settings WHERE id = 1")
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?;

    if let Some(r) = row {
        let run_at_start_int: i32 = r.get("run_at_start");
        let daily_prompt_enabled_int: i32 = r.get("daily_prompt_enabled");
        let micro_break_enabled_int: i32 = r.get("micro_break_enabled");
        Ok(Settings {
            micro_break_interval_mins: r.get::<i64, _>("micro_break_interval_mins") as u64,
            active_break_interval_mins: r.get::<i64, _>("active_break_interval_mins") as u64,
            micro_break_duration_secs: r.get::<i64, _>("micro_break_duration_secs") as u64,
            active_break_duration_secs: r.get::<i64, _>("active_break_duration_secs") as u64,
            run_at_start: run_at_start_int != 0,
            daily_prompt: r.get::<String, _>("daily_prompt"),
            daily_prompt_enabled: daily_prompt_enabled_int != 0,
            micro_break_enabled: micro_break_enabled_int != 0,
            day_start_time: r.get::<i64, _>("day_start_time") as u64,
        })
    } else {
        Ok(AppConfig::default().settings)
    }
}

pub async fn load_reminder_state(pool: &SqlitePool) -> Result<ReminderState, String> {
    let row = sqlx::query("SELECT reminder_state_type, paused_until FROM settings WHERE id = 1")
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?;

    if let Some(r) = row {
        let state_type: String = r.get("reminder_state_type");
        match state_type.as_str() {
            "Active" => Ok(ReminderState::Active),
            "PausedManual" => Ok(ReminderState::PausedManual),
            "PausedUntil" => {
                let paused_until_str: Option<String> = r.get("paused_until");
                if let Some(s) = paused_until_str {
                    if let Ok(dt) = DateTime::parse_from_rfc3339(&s) {
                        return Ok(ReminderState::PausedUntil(dt.with_timezone(&Utc)));
                    }
                }
                Ok(ReminderState::Active)
            }
            "PausedUntilRestart" => Ok(ReminderState::Active),
            _ => Ok(ReminderState::Active),
        }
    } else {
        Ok(ReminderState::Active)
    }
}

pub async fn save_reminder_state(pool: &SqlitePool, state: &ReminderState) -> Result<(), String> {
    let (state_type, paused_until) = match state {
        ReminderState::Active => ("Active", None),
        ReminderState::PausedManual => ("PausedManual", None),
        ReminderState::PausedUntil(dt) => ("PausedUntil", Some(dt.to_rfc3339())),
        ReminderState::PausedUntilRestart => ("PausedUntilRestart", None),
    };

    sqlx::query("UPDATE settings SET reminder_state_type = ?, paused_until = ? WHERE id = 1")
        .bind(state_type)
        .bind(paused_until)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;

    Ok(())
}

pub async fn load_user_progress(pool: &SqlitePool) -> Result<UserProgress, String> {
    let row = sqlx::query("SELECT active_track_id, current_level_number, onboarding_tier, completed_sessions_count, last_completed_at, level_started_at FROM user_progress WHERE id = 1")
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?;

    if let Some(r) = row {
        let current_level_number_val: Option<i64> = r.get("current_level_number");
        Ok(UserProgress {
            active_track_id: r.get("active_track_id"),
            current_level_number: current_level_number_val.map(|l| l as u64),
            onboarding_tier: r.get("onboarding_tier"),
            completed_sessions_count: r.get::<i64, _>("completed_sessions_count") as u64,
            last_completed_at: r.get("last_completed_at"),
            level_started_at: r.get("level_started_at"),
        })
    } else {
        Ok(AppConfig::default().user_progress)
    }
}

pub async fn save_user_progress(pool: &SqlitePool, progress: &UserProgress) -> Result<(), String> {
    sqlx::query("INSERT OR REPLACE INTO user_progress (id, active_track_id, current_level_number, onboarding_tier, completed_sessions_count, last_completed_at, level_started_at) VALUES (1, ?, ?, ?, ?, ?, ?)")
        .bind(&progress.active_track_id)
        .bind(progress.current_level_number.map(|l| l as i64))
        .bind(&progress.onboarding_tier)
        .bind(progress.completed_sessions_count as i64)
        .bind(&progress.last_completed_at)
        .bind(&progress.level_started_at)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn deep_merge(a: &mut Value, b: Value) {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in b {
                if v.is_null() {
                    a.remove(&k);
                } else {
                    deep_merge(a.entry(k).or_insert(Value::Null), v);
                }
            }
        }
        (a, b) => {
            *a = b;
        }
    }
}

pub async fn update_track_meta(
    pool: &SqlitePool,
    track_id: &str,
    new_metadata: Value,
) -> Result<(), String> {
    let row = sqlx::query("SELECT metadata FROM physical_tracks WHERE id = ?")
        .bind(track_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?;

    if let Some(r) = row {
        let metadata_str: Option<String> = r.get("metadata");
        let mut current_meta = metadata_str
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .unwrap_or_else(|| Value::Object(serde_json::Map::new()));

        deep_merge(&mut current_meta, new_metadata);

        let new_meta_str = serde_json::to_string(&current_meta).unwrap_or_default();
        sqlx::query("UPDATE physical_tracks SET metadata = ? WHERE id = ?")
            .bind(new_meta_str)
            .bind(track_id)
            .execute(pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    } else {
        Err(format!("PhysicalTrack with ID {} not found", track_id))
    }
}

pub async fn update_stretch_meta(
    pool: &SqlitePool,
    stretch_name: &str,
    new_metadata: Value,
) -> Result<(), String> {
    let row = sqlx::query("SELECT metadata FROM stretches WHERE name = ?")
        .bind(stretch_name)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?;

    if let Some(r) = row {
        let metadata_str: Option<String> = r.get("metadata");
        let mut current_meta = metadata_str
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .unwrap_or_else(|| Value::Object(serde_json::Map::new()));

        deep_merge(&mut current_meta, new_metadata);

        let new_meta_str = serde_json::to_string(&current_meta).unwrap_or_default();
        sqlx::query("UPDATE stretches SET metadata = ? WHERE name = ?")
            .bind(new_meta_str)
            .bind(stretch_name)
            .execute(pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    } else {
        Err(format!("Stretch with name {} not found", stretch_name))
    }
}

pub async fn load_app_config(pool: &SqlitePool) -> Result<AppConfig, String> {
    // 1. Settings
    let settings = load_settings(pool).await?;

    // 3. Reflection Prompts
    let reflection_prompts = sqlx::query("SELECT prompt FROM reflection_prompts")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|row| row.get("prompt"))
        .collect::<Vec<_>>();

    // 4. Stretches
    let stretches = sqlx::query("SELECT name, description, duration_secs, difficulty_level, sets, reps, video_url, image_url, is_unilateral, equipment, rest_secs, metadata FROM stretches")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|row| {
            let equipment_str: String = row.get("equipment");
            let equipment: Vec<String> = serde_json::from_str(&equipment_str).unwrap_or_default();
            let metadata_str: Option<String> = row.get("metadata");
            let metadata: Option<Value> = metadata_str.and_then(|s| serde_json::from_str(&s).ok());
            let is_unilateral_int: i32 = row.get("is_unilateral");
            Stretch {
                name: row.get("name"),
                description: row.get("description"),
                duration_secs: row.get::<i64, _>("duration_secs") as u64,
                difficulty_level: row.get("difficulty_level"),
                sets: row.get::<i64, _>("sets") as u64,
                reps: row.get("reps"),
                video_url: row.get("video_url"),
                image_url: row.get("image_url"),
                is_unilateral: is_unilateral_int != 0,
                equipment,
                rest_secs: row.get::<i64, _>("rest_secs") as u64,
                metadata,
            }
        })
        .collect::<Vec<_>>();

    // 5. Tracks
    let mut tracks = Vec::new();
    let track_rows = sqlx::query("SELECT id, name, description, metadata FROM physical_tracks")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;

    for row in track_rows {
        let id: String = row.get("id");
        let name: String = row.get("name");
        let description: String = row.get("description");
        let metadata_str: Option<String> = row.get("metadata");
        let metadata: Option<Value> = metadata_str.and_then(|s| serde_json::from_str(&s).ok());

        // Levels
        let levels = sqlx::query("SELECT level_number, title, description, target_duration_secs, video_url, image_url, is_unilateral, equipment, rest_secs, reps, sets FROM levels WHERE track_id = ? ORDER BY level_number")
            .bind(&id)
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|l_row| {
                let equipment_str: String = l_row.get("equipment");
                let equipment: Vec<String> = serde_json::from_str(&equipment_str).unwrap_or_default();
                let is_unilateral_int: i32 = l_row.get("is_unilateral");
                let sets_val: Option<i64> = l_row.get("sets");
                Level {
                    level_number: l_row.get::<i64, _>("level_number") as u64,
                    title: l_row.get("title"),
                    description: l_row.get("description"),
                    target_duration_secs: l_row.get::<i64, _>("target_duration_secs") as u64,
                    video_url: l_row.get("video_url"),
                    image_url: l_row.get("image_url"),
                    is_unilateral: is_unilateral_int != 0,
                    equipment,
                    rest_secs: l_row.get::<i64, _>("rest_secs") as u64,
                    reps: l_row.get("reps"),
                    sets: sets_val.map(|s| s as u64),
                }
            })
            .collect::<Vec<_>>();

        // Custom Exercises
        let custom_exercises = sqlx::query("SELECT id, name, description, execution_notes, category, target_muscles, muscle_groups, difficulty, duration_secs, sets, reps, reps_min, reps_max, video_url, image_url, is_unilateral, equipment, rest_secs FROM custom_exercises WHERE track_id = ?")
            .bind(&id)
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?;

        let exercises = if custom_exercises.is_empty() {
            None
        } else {
            Some(
                custom_exercises
                    .into_iter()
                    .map(|e_row| {
                        let target_muscles_str: String = e_row.get("target_muscles");
                        let target_muscles: Vec<String> =
                            serde_json::from_str(&target_muscles_str).unwrap_or_default();
                        let muscle_groups_str: String = e_row.get("muscle_groups");
                        let muscle_groups: Vec<String> =
                            serde_json::from_str(&muscle_groups_str).unwrap_or_default();
                        let equipment_str: String = e_row.get("equipment");
                        let equipment: Vec<String> =
                            serde_json::from_str(&equipment_str).unwrap_or_default();
                        let is_unilateral_int: i32 = e_row.get("is_unilateral");
                        let reps_min_val: Option<i64> = e_row.get("reps_min");
                        let reps_max_val: Option<i64> = e_row.get("reps_max");
                        CustomExercise {
                            id: e_row.get("id"),
                            name: e_row.get("name"),
                            description: e_row.get("description"),
                            execution_notes: e_row.get("execution_notes"),
                            category: e_row.get("category"),
                            target_muscles,
                            muscle_groups,
                            difficulty: e_row.get("difficulty"),
                            duration_secs: e_row.get::<i64, _>("duration_secs") as u64,
                            sets: e_row.get::<i64, _>("sets") as u64,
                            reps: e_row.get("reps"),
                            reps_min: reps_min_val.map(|r| r as u64),
                            reps_max: reps_max_val.map(|r| r as u64),
                            video_url: e_row.get("video_url"),
                            image_url: e_row.get("image_url"),
                            is_unilateral: is_unilateral_int != 0,
                            equipment,
                            rest_secs: e_row.get::<i64, _>("rest_secs") as u64,
                        }
                    })
                    .collect::<Vec<_>>(),
            )
        };

        tracks.push(PhysicalTrack {
            id,
            name,
            description,
            levels,
            exercises,
            metadata,
        });
    }

    // 6. User Progress
    let user_progress = load_user_progress(pool).await?;

    Ok(AppConfig {
        settings,
        reflection_prompts,
        stretches,
        tracks,
        user_progress,
    })
}

pub async fn save_app_config(pool: &SqlitePool, config: &AppConfig) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;

    // 1. Settings
    sqlx::query("INSERT OR REPLACE INTO settings (id, micro_break_interval_mins, active_break_interval_mins, micro_break_duration_secs, active_break_duration_secs, run_at_start, daily_prompt, daily_prompt_enabled, micro_break_enabled, day_start_time) VALUES (1, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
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
    sqlx::query("DELETE FROM reflection_prompts")
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let prompts: Vec<String> = config.reflection_prompts.clone();
    for chunk in prompts.chunks(900) {
        if chunk.is_empty() {
            continue;
        }
        let mut query = String::from("INSERT INTO reflection_prompts (prompt) VALUES ");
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
    sqlx::query("DELETE FROM stretches")
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    if !config.stretches.is_empty() {
        let chunk_size = 999 / 12;
        for chunk in config.stretches.chunks(chunk_size) {
            let mut query_builder: sqlx::QueryBuilder<sqlx::Sqlite> = sqlx::QueryBuilder::new(
                "INSERT INTO stretches (name, description, duration_secs, difficulty_level, sets, reps, video_url, image_url, is_unilateral, equipment, rest_secs, metadata) "
            );

            query_builder.push_values(chunk, |mut b, stretch| {
                let equipment_str =
                    serde_json::to_string(&stretch.equipment).unwrap_or_else(|_| "[]".to_string());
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

    // 5. Tracks, levels, exercises
    sqlx::query("DELETE FROM levels")
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("DELETE FROM custom_exercises")
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("DELETE FROM physical_tracks")
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    if !config.tracks.is_empty() {
        // Flatten tracks
        for chunk in config.tracks.chunks(200) {
            let mut qb = sqlx::QueryBuilder::new(
                "INSERT INTO physical_tracks (id, name, description, metadata) ",
            );
            qb.push_values(chunk, |mut b, track| {
                let metadata_str = track
                    .metadata
                    .as_ref()
                    .map(|m| serde_json::to_string(m).unwrap_or_default());
                b.push_bind(&track.id)
                    .push_bind(&track.name)
                    .push_bind(&track.description)
                    .push_bind(metadata_str);
            });
            qb.build()
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }

        // Flatten levels
        let mut all_levels = Vec::new();
        for track in &config.tracks {
            for level in &track.levels {
                all_levels.push((&track.id, level));
            }
        }

        for chunk in all_levels.chunks(80) {
            let mut qb = sqlx::QueryBuilder::new("INSERT INTO levels (track_id, level_number, title, description, target_duration_secs, video_url, image_url, is_unilateral, equipment, rest_secs, reps, sets) ");
            qb.push_values(chunk, |mut b, (track_id, level)| {
                let equipment_str =
                    serde_json::to_string(&level.equipment).unwrap_or_else(|_| "[]".to_string());
                b.push_bind(*track_id)
                    .push_bind(level.level_number as i64)
                    .push_bind(&level.title)
                    .push_bind(&level.description)
                    .push_bind(level.target_duration_secs as i64)
                    .push_bind(&level.video_url)
                    .push_bind(&level.image_url)
                    .push_bind(if level.is_unilateral { 1 } else { 0 })
                    .push_bind(equipment_str)
                    .push_bind(level.rest_secs as i64)
                    .push_bind(&level.reps)
                    .push_bind(level.sets.map(|s| s as i64));
            });
            qb.build()
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }

        // Flatten exercises
        let mut all_exercises = Vec::new();
        for track in &config.tracks {
            if let Some(ref exercises) = track.exercises {
                for ex in exercises {
                    all_exercises.push((&track.id, ex));
                }
            }
        }

        for chunk in all_exercises.chunks(50) {
            let mut qb = sqlx::QueryBuilder::new("INSERT INTO custom_exercises (track_id, id, name, description, execution_notes, category, target_muscles, muscle_groups, difficulty, duration_secs, sets, reps, reps_min, reps_max, video_url, image_url, is_unilateral, equipment, rest_secs) ");
            qb.push_values(chunk, |mut b, (track_id, ex)| {
                let target_muscles_str =
                    serde_json::to_string(&ex.target_muscles).unwrap_or_else(|_| "[]".to_string());
                let muscle_groups_str =
                    serde_json::to_string(&ex.muscle_groups).unwrap_or_else(|_| "[]".to_string());
                let equipment_str =
                    serde_json::to_string(&ex.equipment).unwrap_or_else(|_| "[]".to_string());

                b.push_bind(*track_id)
                    .push_bind(&ex.id)
                    .push_bind(&ex.name)
                    .push_bind(&ex.description)
                    .push_bind(&ex.execution_notes)
                    .push_bind(&ex.category)
                    .push_bind(target_muscles_str)
                    .push_bind(muscle_groups_str)
                    .push_bind(&ex.difficulty)
                    .push_bind(ex.duration_secs as i64)
                    .push_bind(ex.sets as i64)
                    .push_bind(&ex.reps)
                    .push_bind(ex.reps_min.map(|r| r as i64))
                    .push_bind(ex.reps_max.map(|r| r as i64))
                    .push_bind(&ex.video_url)
                    .push_bind(&ex.image_url)
                    .push_bind(if ex.is_unilateral { 1 } else { 0 })
                    .push_bind(equipment_str)
                    .push_bind(ex.rest_secs as i64);
            });
            qb.build()
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }
    }

    // 6. User Progress
    sqlx::query("INSERT OR REPLACE INTO user_progress (id, active_track_id, current_level_number, onboarding_tier, completed_sessions_count, last_completed_at, level_started_at) VALUES (1, ?, ?, ?, ?, ?, ?)")
        .bind(&config.user_progress.active_track_id)
        .bind(config.user_progress.current_level_number.map(|l| l as i64))
        .bind(&config.user_progress.onboarding_tier)
        .bind(config.user_progress.completed_sessions_count as i64)
        .bind(&config.user_progress.last_completed_at)
        .bind(&config.user_progress.level_started_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}
