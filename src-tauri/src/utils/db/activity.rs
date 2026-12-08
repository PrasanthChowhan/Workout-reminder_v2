use crate::core::models::UserProgress;
use serde_json::Value;
use sqlx::{Row, SqlitePool};

pub async fn increment_sessions_and_advance_level(
    pool: &SqlitePool,
) -> Result<UserProgress, String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;

    let row = sqlx::query("SELECT active_track_id, current_level_number, onboarding_tier, completed_sessions_count, last_completed_at, level_started_at FROM user_progress WHERE id = 1")
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    let active_track_id: Option<String> = row.get("active_track_id");
    let mut current_level_number: Option<i64> = row.get("current_level_number");
    let onboarding_tier: Option<String> = row.get("onboarding_tier");
    let mut completed_sessions_count: i64 = row.get("completed_sessions_count");

    completed_sessions_count += 1;
    let last_completed_at = Some(chrono::Utc::now().to_rfc3339());
    let mut level_started_at: Option<String> = row.get("level_started_at");

    if completed_sessions_count >= 1 {
        if let (Some(ref track_id), Some(curr_lvl)) = (&active_track_id, current_level_number) {
            // Load track metadata to check excluded exercises
            let track_row = sqlx::query("SELECT metadata FROM physical_tracks WHERE id = ?")
                .bind(track_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;

            let mut excluded_exercises = Vec::new();
            if let Some(tr) = track_row {
                let metadata_str: Option<String> = tr.get("metadata");
                if let Some(metadata) =
                    metadata_str.and_then(|s| serde_json::from_str::<Value>(&s).ok())
                {
                    if let Some(excluded) = metadata.get("excluded_exercises") {
                        if let Some(arr) = excluded.as_array() {
                            excluded_exercises = arr
                                .iter()
                                .filter_map(|val| val.as_str().map(|s| s.to_string()))
                                .collect();
                        }
                    }
                }
            }

            // Get all level titles & level numbers for this track
            let levels = sqlx::query(
                "SELECT level_number, title FROM levels WHERE track_id = ? ORDER BY level_number",
            )
            .bind(track_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

            let max_levels = levels.len() as i64;
            let mut next_level = curr_lvl + 1;

            while next_level <= max_levels {
                if let Some(lvl) = levels
                    .iter()
                    .find(|l| l.get::<i64, _>("level_number") == next_level)
                {
                    let title: String = lvl.get("title");
                    if excluded_exercises.contains(&title) {
                        next_level += 1;
                        continue;
                    }
                }
                break;
            }

            if next_level <= max_levels {
                current_level_number = Some(next_level);
                completed_sessions_count = 0;
                level_started_at = Some(chrono::Utc::now().to_rfc3339());
            }
        }
    }

    sqlx::query("UPDATE user_progress SET completed_sessions_count = ?, last_completed_at = ?, current_level_number = ?, level_started_at = ? WHERE id = 1")
        .bind(completed_sessions_count)
        .bind(&last_completed_at)
        .bind(current_level_number)
        .bind(&level_started_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    tx.commit().await.map_err(|e| e.to_string())?;

    Ok(UserProgress {
        active_track_id,
        current_level_number: current_level_number.map(|l| l as u64),
        onboarding_tier,
        completed_sessions_count: completed_sessions_count as u64,
        last_completed_at,
        level_started_at,
    })
}

pub async fn log_event(
    pool: &SqlitePool,
    event_type: &str,
    reference_id: Option<&str>,
    fsrs_grade: Option<i32>,
    metadata: Option<&str>,
) -> Result<(), String> {
    let occurred_at = chrono::Utc::now().timestamp_millis();
    let local_date = chrono::Local::now().format("%Y-%m-%d").to_string();

    sqlx::query(
        "INSERT OR IGNORE INTO activity_log (event_type, occurred_at, local_date, reference_id, fsrs_grade, metadata)
         VALUES (?, ?, ?, ?, ?, ?)"
    )
    .bind(event_type)
    .bind(occurred_at)
    .bind(&local_date)
    .bind(reference_id)
    .bind(fsrs_grade)
    .bind(metadata)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok(())
}

pub(super) fn calculate_streaks(dates: &[String], today: chrono::NaiveDate) -> (i64, i64) {
    if dates.is_empty() {
        return (0, 0);
    }

    use chrono::NaiveDate;
    let mut parsed_dates: Vec<NaiveDate> = dates
        .iter()
        .filter_map(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .collect();

    parsed_dates.sort();
    parsed_dates.dedup();

    if parsed_dates.is_empty() {
        return (0, 0);
    }

    let mut longest_streak = 1;
    let mut temp_streak = 1;

    for i in 1..parsed_dates.len() {
        let prev = parsed_dates[i - 1];
        let curr = parsed_dates[i];
        let diff = (curr - prev).num_days();

        if diff == 1 {
            temp_streak += 1;
        } else if diff > 1 {
            temp_streak = 1;
        }
        if temp_streak > longest_streak {
            longest_streak = temp_streak;
        }
    }

    let Some(last_date) = parsed_dates.last() else {
        return (0, 0);
    };
    let diff_from_today = (today - *last_date).num_days();

    let current_streak = if diff_from_today == 0 || diff_from_today == 1 {
        let mut streak = 1;
        for i in (1..parsed_dates.len()).rev() {
            let prev = parsed_dates[i - 1];
            let curr = parsed_dates[i];
            if (curr - prev).num_days() == 1 {
                streak += 1;
            } else {
                break;
            }
        }
        streak
    } else {
        0
    };

    (current_streak, longest_streak)
}

pub async fn get_statistics(
    pool: &SqlitePool,
) -> Result<crate::core::models::StatisticsPayload, String> {
    use crate::core::models::{
        FsrsBreakdown, HeatmapDay, RecentCheckin, RecentExercise, StatCounters, StatisticsPayload,
    };

    let total_sessions: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM activity_log WHERE event_type = 'session_completed'",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;

    let total_notes_recalled: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM activity_log WHERE event_type = 'fsrs_review'")
            .fetch_one(pool)
            .await
            .map_err(|e| e.to_string())?;

    let current_year = chrono::Local::now().format("%Y").to_string();
    let year_pattern = format!("{}-%", current_year);
    let active_days_this_year: i64 = sqlx::query_scalar(
        "SELECT COUNT(DISTINCT local_date) FROM activity_log WHERE local_date LIKE ?",
    )
    .bind(&year_pattern)
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;

    let rows = sqlx::query("SELECT DISTINCT local_date FROM activity_log ORDER BY local_date ASC")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;

    let dates: Vec<String> = rows
        .iter()
        .map(|r| r.get::<String, _>("local_date"))
        .collect();
    let today = chrono::Local::now().date_naive();
    let (current_streak, longest_streak) = calculate_streaks(&dates, today);

    let heatmap_rows = sqlx::query(
        "SELECT local_date, COUNT(*) as count FROM activity_log GROUP BY local_date ORDER BY local_date ASC"
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;

    let heatmap: Vec<HeatmapDay> = heatmap_rows
        .iter()
        .map(|r| HeatmapDay {
            date: r.get("local_date"),
            count: r.get::<i64, _>("count"),
        })
        .collect();

    let again_cnt: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM activity_log WHERE event_type = 'fsrs_review' AND fsrs_grade = 1",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    let hard_cnt: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM activity_log WHERE event_type = 'fsrs_review' AND fsrs_grade = 2",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    let good_cnt: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM activity_log WHERE event_type = 'fsrs_review' AND fsrs_grade = 3",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    let easy_cnt: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM activity_log WHERE event_type = 'fsrs_review' AND fsrs_grade = 4",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;

    let fsrs_breakdown = FsrsBreakdown {
        again: again_cnt,
        hard: hard_cnt,
        good: good_cnt,
        easy: easy_cnt,
    };

    let exercise_rows = sqlx::query(
        "SELECT metadata as exercise_id, occurred_at FROM activity_log 
         WHERE event_type = 'exercise_completed' AND metadata IS NOT NULL 
         ORDER BY occurred_at DESC LIMIT 20",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;

    let recent_exercises: Vec<RecentExercise> = exercise_rows
        .iter()
        .map(|r| RecentExercise {
            exercise_id: r.get("exercise_id"),
            completed_at: r.get("occurred_at"),
        })
        .collect();

    let checkin_rows = sqlx::query(
        "SELECT local_date, metadata FROM activity_log 
         WHERE event_type = 'daily_question' 
         ORDER BY occurred_at DESC LIMIT 10",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;

    let recent_checkins: Vec<RecentCheckin> = checkin_rows
        .iter()
        .map(|r| {
            let metadata_str: String = r.get("metadata");
            let val: serde_json::Value =
                serde_json::from_str(&metadata_str).unwrap_or(serde_json::Value::Null);
            let response = val
                .get("response")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string();
            RecentCheckin {
                local_date: r.get("local_date"),
                response,
            }
        })
        .collect();

    Ok(StatisticsPayload {
        counters: StatCounters {
            total_sessions,
            total_notes_recalled,
            current_streak,
            longest_streak,
            active_days_this_year,
        },
        heatmap,
        fsrs_breakdown,
        recent_exercises,
        recent_checkins,
    })
}

pub async fn check_daily_question_answered(
    pool: &SqlitePool,
    local_date: &str,
) -> Result<bool, String> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM activity_log WHERE event_type = 'daily_question' AND reference_id = ?")
        .bind(local_date)
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(count > 0)
}

pub async fn insert_daily_question_response(
    pool: &SqlitePool,
    local_date: &str,
    response: &str,
) -> Result<(), String> {
    let occurred_at = chrono::Utc::now().timestamp_millis();
    let metadata = serde_json::json!({ "response": response }).to_string();

    sqlx::query(
        "INSERT OR IGNORE INTO activity_log (event_type, occurred_at, local_date, reference_id, metadata)
         VALUES ('daily_question', ?, ?, ?, ?)"
    )
    .bind(occurred_at)
    .bind(local_date)
    .bind(local_date)
    .bind(metadata)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok(())
}
