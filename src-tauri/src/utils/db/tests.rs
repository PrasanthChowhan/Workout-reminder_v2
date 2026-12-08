#[cfg(test)]
mod unit_tests {
    use crate::core::models::AppConfig;
    use crate::utils::db::activity::calculate_streaks;
    use crate::utils::db::*;
    use std::time::SystemTime;

    #[tokio::test]
    async fn test_database_migration_from_json() {
        let timestamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let temp_dir = std::env::temp_dir().join(format!("workout_test_{}", timestamp));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let pool = init_db(&temp_dir).await.unwrap();

        let config_path = temp_dir.join("config.json");
        let default_config = AppConfig::default();
        let json_str = serde_json::to_string(&default_config).unwrap();
        std::fs::write(&config_path, json_str).unwrap();

        migrate_json_to_db(&pool, &config_path).await.unwrap();

        // Check if config.json.bak was created
        let mut bak_path = config_path.clone();
        bak_path.set_extension("json.bak");
        assert!(bak_path.exists());
        assert!(!config_path.exists());

        // Validate retrieved config from DB matches original
        let loaded = load_app_config(&pool).await.unwrap();
        assert_eq!(
            loaded.settings.micro_break_interval_mins,
            default_config.settings.micro_break_interval_mins
        );
        assert_eq!(
            loaded.settings.active_break_interval_mins,
            default_config.settings.active_break_interval_mins
        );
        assert_eq!(loaded.stretches.len(), default_config.stretches.len());

        // Cleanup
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_calculate_streaks_logic() {
        use chrono::NaiveDate;

        let today = NaiveDate::from_ymd_opt(2026, 8, 14).unwrap();

        // Case 1: Empty
        assert_eq!(calculate_streaks(&[], today), (0, 0));

        // Case 2: Consecutive days including today
        let dates1 = vec![
            "2026-08-12".to_string(),
            "2026-08-13".to_string(),
            "2026-08-14".to_string(),
        ];
        assert_eq!(calculate_streaks(&dates1, today), (3, 3));

        // Case 3: Consecutive days ending yesterday
        let dates2 = vec!["2026-08-12".to_string(), "2026-08-13".to_string()];
        assert_eq!(calculate_streaks(&dates2, today), (2, 2));

        // Case 4: Gap and island
        let dates3 = vec![
            "2026-08-08".to_string(),
            "2026-08-09".to_string(),
            "2026-08-10".to_string(),
            "2026-08-13".to_string(),
            "2026-08-14".to_string(),
        ];
        assert_eq!(calculate_streaks(&dates3, today), (2, 3));

        // Case 5: Month/year boundary
        let today_new_year = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        let dates4 = vec![
            "2026-12-30".to_string(),
            "2026-12-31".to_string(),
            "2027-01-01".to_string(),
        ];
        assert_eq!(calculate_streaks(&dates4, today_new_year), (3, 3));
    }

    #[tokio::test]
    async fn test_event_logging_and_deduplication() {
        let timestamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let temp_dir = std::env::temp_dir().join(format!("workout_test_log_{}", timestamp));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let pool = init_db(&temp_dir).await.unwrap();

        // Log one event
        log_event(&pool, "session_completed", Some("session-1"), None, None)
            .await
            .unwrap();

        // Log the same event again (should be ignored by UNIQUE constraint)
        log_event(&pool, "session_completed", Some("session-1"), None, None)
            .await
            .unwrap();

        // Check count of session_completed in DB
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM activity_log WHERE event_type = 'session_completed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(count, 1);

        // Cleanup
        let _ = std::fs::remove_dir_all(temp_dir);
    }

    #[tokio::test]
    async fn test_statistics_aggregation() {
        let timestamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let temp_dir = std::env::temp_dir().join(format!("workout_test_stats_{}", timestamp));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let pool = init_db(&temp_dir).await.unwrap();

        // Log session
        log_event(&pool, "session_completed", Some("s-1"), None, None)
            .await
            .unwrap();

        // Log exercise
        log_event(
            &pool,
            "exercise_completed",
            Some("s-1-ex"),
            None,
            Some("Hamstring Stretch"),
        )
        .await
        .unwrap();

        // Log FSRS review with grades
        log_event(&pool, "fsrs_review", Some("f-1"), Some(3), Some("card-1"))
            .await
            .unwrap(); // Good
        log_event(&pool, "fsrs_review", Some("f-2"), Some(4), Some("card-1"))
            .await
            .unwrap(); // Easy
        log_event(&pool, "fsrs_review", Some("f-3"), Some(1), Some("card-2"))
            .await
            .unwrap(); // Again

        let stats = get_statistics(&pool).await.unwrap();

        assert_eq!(stats.counters.total_sessions, 1);
        assert_eq!(stats.counters.total_notes_recalled, 3);
        assert_eq!(stats.fsrs_breakdown.good, 1);
        assert_eq!(stats.fsrs_breakdown.easy, 1);
        assert_eq!(stats.fsrs_breakdown.again, 1);
        assert_eq!(stats.fsrs_breakdown.hard, 0);

        assert_eq!(stats.recent_exercises.len(), 1);
        assert_eq!(stats.recent_exercises[0].exercise_id, "Hamstring Stretch");

        // Cleanup
        let _ = std::fs::remove_dir_all(temp_dir);
    }
}

#[cfg(test)]
mod bench_tests {
    use crate::core::models::{JsonConcept, JsonImportSchema, JsonMetadata, JsonVariant};
    use crate::utils::db::*;
    use std::time::Instant;
    use std::time::SystemTime;

    #[tokio::test]
    async fn bench_import_recall() {
        let timestamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let temp_dir = std::env::temp_dir().join(format!("workout_bench_{}", timestamp));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let pool = init_db(&temp_dir).await.unwrap();

        let mut concepts = Vec::new();
        for i in 0..100 {
            let mut variants = Vec::new();
            for j in 0..10 {
                variants.push(JsonVariant {
                    variant_id: format!("variant_{}_{}", i, j),
                    difficulty: "easy".to_string(),
                    scenario_prose: format!("scenario {}", j),
                    scenario_code_snippet: Some(format!("code {}", j)),
                    hint: format!("hint {}", j),
                    target_answer_prose: format!("answer {}", j),
                    target_answer_code: Some(format!("code {}", j)),
                    common_trap: format!("trap {}", j),
                    explanation: format!("explanation {}", j),
                });
            }
            concepts.push(JsonConcept {
                concept_id: format!("concept_{}", i),
                concept_title: format!("Title {}", i),
                tags: vec!["tag1".to_string(), "tag2".to_string()],
                variants,
            });
        }

        let data = JsonImportSchema {
            metadata: Some(JsonMetadata {
                source_title: Some("Bench".to_string()),
                source_url: Some("http://bench".to_string()),
            }),
            concepts: concepts.clone(),
        };

        let start = Instant::now();
        import_recall_json_to_db(&pool, data.clone()).await.unwrap();
        let duration1 = start.elapsed();
        println!("BASELINE - First import (inserts): {:?}", duration1);

        let start2 = Instant::now();
        import_recall_json_to_db(&pool, data).await.unwrap();
        let duration2 = start2.elapsed();
        println!("BASELINE - Second import (updates): {:?}", duration2);
    }
}
