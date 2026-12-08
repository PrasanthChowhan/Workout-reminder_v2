use crate::core::models::{RecallConcept, RecallVariant};
use chrono::{DateTime, Utc};
use sqlx::{Row, SqlitePool};

pub async fn set_variant_archived(
    pool: &SqlitePool,
    variant_id: &str,
    is_archived: bool,
) -> Result<(), String> {
    let val = if is_archived { 1 } else { 0 };
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;

    sqlx::query("UPDATE recall_variants SET is_archived = ? WHERE variant_id = ?")
        .bind(val)
        .bind(variant_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    // If restoring a variant whose parent concept was archived, unarchive the parent concept too
    // so the restored card immediately becomes visible on the active board.
    if !is_archived {
        sqlx::query(
            "UPDATE recall_concepts SET is_archived = 0
             WHERE concept_id = (SELECT concept_id FROM recall_variants WHERE variant_id = ?)",
        )
        .bind(variant_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    }

    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn set_concept_archived(
    pool: &SqlitePool,
    concept_id: &str,
    is_archived: bool,
) -> Result<(), String> {
    let val = if is_archived { 1 } else { 0 };
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;

    sqlx::query("UPDATE recall_concepts SET is_archived = ? WHERE concept_id = ?")
        .bind(val)
        .bind(concept_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    sqlx::query("UPDATE recall_variants SET is_archived = ? WHERE concept_id = ?")
        .bind(val)
        .bind(concept_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn set_source_archived(
    pool: &SqlitePool,
    source_title: Option<&str>,
    is_archived: bool,
) -> Result<(), String> {
    let val = if is_archived { 1 } else { 0 };
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;

    match source_title {
        Some(title) => {
            sqlx::query("UPDATE recall_concepts SET is_archived = ? WHERE source_title = ?")
                .bind(val)
                .bind(title)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            sqlx::query(
                "UPDATE recall_variants SET is_archived = ?
                 WHERE concept_id IN (SELECT concept_id FROM recall_concepts WHERE source_title = ?)",
            )
            .bind(val)
            .bind(title)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        }
        None => {
            sqlx::query("UPDATE recall_concepts SET is_archived = ? WHERE source_title IS NULL")
                .bind(val)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            sqlx::query(
                "UPDATE recall_variants SET is_archived = ?
                 WHERE concept_id IN (SELECT concept_id FROM recall_concepts WHERE source_title IS NULL)",
            )
            .bind(val)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        }
    }

    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn delete_variant_permanently(pool: &SqlitePool, variant_id: &str) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;

    let concept_id: Option<String> =
        sqlx::query_scalar("SELECT concept_id FROM recall_variants WHERE variant_id = ?")
            .bind(variant_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

    sqlx::query("DELETE FROM recall_variants WHERE variant_id = ?")
        .bind(variant_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    if let Some(cid) = concept_id {
        let remaining: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM recall_variants WHERE concept_id = ?")
                .bind(&cid)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        if remaining == 0 {
            sqlx::query("DELETE FROM recall_concepts WHERE concept_id = ?")
                .bind(&cid)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }
    }

    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn delete_concept_permanently(pool: &SqlitePool, concept_id: &str) -> Result<(), String> {
    sqlx::query("DELETE FROM recall_concepts WHERE concept_id = ?")
        .bind(concept_id)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn get_archived_recall_concepts(pool: &SqlitePool) -> Result<Vec<RecallConcept>, String> {
    let rows = sqlx::query(
        "SELECT c.concept_id, c.concept_title, c.tags, c.source_title, c.source_url,
                c.is_starred, c.is_archived AS c_archived,
                v.variant_id, v.difficulty_level, v.scenario_prose, v.scenario_code_snippet,
                v.hint, v.target_answer_prose, v.target_answer_code, v.common_trap, v.explanation,
                v.due_date, v.stability, v.difficulty, v.elapsed_days, v.scheduled_days,
                v.reps, v.lapses, v.state, v.last_review, v.is_archived AS v_archived
         FROM recall_concepts c
         JOIN recall_variants v ON v.concept_id = c.concept_id
         WHERE c.is_archived = 1 OR v.is_archived = 1",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;

    let mut concepts_map: std::collections::HashMap<String, RecallConcept> =
        std::collections::HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for r in rows {
        let concept_id: String = r.get("concept_id");
        if !concepts_map.contains_key(&concept_id) {
            let tags_str: String = r.get("tags");
            let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
            order.push(concept_id.clone());
            concepts_map.insert(
                concept_id.clone(),
                RecallConcept {
                    concept_id: concept_id.clone(),
                    concept_title: r.get("concept_title"),
                    tags,
                    source_title: r.get("source_title"),
                    source_url: r.get("source_url"),
                    is_starred: r.get::<i32, _>("is_starred") != 0,
                    is_archived: r.get::<i32, _>("c_archived") != 0,
                    variants: Vec::new(),
                },
            );
        }

        let due_date_str: String = r.get("due_date");
        let due_date = DateTime::parse_from_rfc3339(&due_date_str)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());
        let last_review_str: Option<String> = r.get("last_review");
        let last_review = last_review_str.and_then(|s| {
            DateTime::parse_from_rfc3339(&s)
                .map(|dt| dt.with_timezone(&Utc))
                .ok()
        });

        let variant = RecallVariant {
            variant_id: r.get("variant_id"),
            concept_id: concept_id.clone(),
            difficulty_level: r.get("difficulty_level"),
            scenario_prose: r.get("scenario_prose"),
            scenario_code_snippet: r.get("scenario_code_snippet"),
            hint: r.get("hint"),
            target_answer_prose: r.get("target_answer_prose"),
            target_answer_code: r.get("target_answer_code"),
            common_trap: r.get("common_trap"),
            explanation: r.get("explanation"),
            due_date,
            stability: r.get("stability"),
            difficulty: r.get("difficulty"),
            elapsed_days: r.get::<i64, _>("elapsed_days") as u64,
            scheduled_days: r.get::<i64, _>("scheduled_days") as u64,
            reps: r.get::<i32, _>("reps") as u32,
            lapses: r.get::<i32, _>("lapses") as u32,
            state: r.get::<i32, _>("state") as u32,
            last_review,
            is_archived: r.get::<i32, _>("v_archived") != 0,
        };

        if let Some(concept) = concepts_map.get_mut(&concept_id) {
            concept.variants.push(variant);
        }
    }

    Ok(order
        .into_iter()
        .filter_map(|id| concepts_map.remove(&id))
        .collect())
}
