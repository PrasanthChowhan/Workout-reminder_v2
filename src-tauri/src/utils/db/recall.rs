use super::activity::log_event;
use crate::core::models::{
    JsonConcept, JsonImportSchema, JsonMetadata, JsonVariant, RecallConcept, RecallSessionCard,
    RecallVariant,
};
use chrono::{DateTime, Utc};
use sqlx::{QueryBuilder, Row, Sqlite, SqlitePool};

pub async fn update_variant_srs(
    pool: &SqlitePool,
    variant_id: &str,
    rating: u32,
    reference_id: Option<&str>,
) -> Result<(), String> {
    let row = sqlx::query(
        "SELECT due_date, stability, difficulty, elapsed_days, scheduled_days, reps, lapses, state, last_review
         FROM recall_variants WHERE variant_id = ?"
    )
    .bind(variant_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| e.to_string())?;

    if let Some(r) = row {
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

        let current_state = crate::core::fsrs::FsrsState {
            due_date,
            stability: r.get("stability"),
            difficulty: r.get("difficulty"),
            elapsed_days: r.get::<i64, _>("elapsed_days") as u64,
            scheduled_days: r.get::<i64, _>("scheduled_days") as u64,
            reps: r.get::<i32, _>("reps") as u32,
            lapses: r.get::<i32, _>("lapses") as u32,
            state: r.get::<i32, _>("state") as u32,
            last_review,
        };

        let next_state = crate::core::fsrs::review(current_state, rating, Utc::now());

        let due_date_str = next_state.due_date.to_rfc3339();
        let last_review_str = next_state.last_review.map(|dt| dt.to_rfc3339());

        sqlx::query(
            "UPDATE recall_variants SET
                due_date = ?,
                stability = ?,
                difficulty = ?,
                elapsed_days = ?,
                scheduled_days = ?,
                reps = ?,
                lapses = ?,
                state = ?,
                last_review = ?
             WHERE variant_id = ?",
        )
        .bind(&due_date_str)
        .bind(next_state.stability)
        .bind(next_state.difficulty)
        .bind(next_state.elapsed_days as i64)
        .bind(next_state.scheduled_days as i64)
        .bind(next_state.reps as i32)
        .bind(next_state.lapses as i32)
        .bind(next_state.state as i32)
        .bind(last_review_str)
        .bind(variant_id)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;

        // Log FSRS review event
        let ref_id_str;
        let ref_id = match reference_id {
            Some(id) => id,
            None => {
                ref_id_str = format!(
                    "fsrs-{}-{}",
                    variant_id,
                    chrono::Utc::now().timestamp_millis()
                );
                &ref_id_str
            }
        };
        log_event(
            pool,
            "fsrs_review",
            Some(ref_id),
            Some(rating as i32),
            Some(variant_id),
        )
        .await?;
    }
    Ok(())
}

pub async fn import_recall_json_to_db(
    pool: &SqlitePool,
    data: JsonImportSchema,
) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;

    let source_title = data.metadata.as_ref().and_then(|m| m.source_title.clone());
    let source_url = data.metadata.as_ref().and_then(|m| m.source_url.clone());

    let mut variants_flat = Vec::new();

    let concepts_chunk_size = 900 / 5;
    if !data.concepts.is_empty() {
        for chunk in data.concepts.chunks(concepts_chunk_size) {
            let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                "INSERT INTO recall_concepts (concept_id, concept_title, tags, source_title, source_url) "
            );

            qb.push_values(chunk.iter(), |mut b, concept| {
                let tags_json =
                    serde_json::to_string(&concept.tags).unwrap_or_else(|_| "[]".to_string());
                b.push_bind(&concept.concept_id)
                    .push_bind(&concept.concept_title)
                    .push_bind(tags_json)
                    .push_bind(&source_title)
                    .push_bind(&source_url);

                for variant in &concept.variants {
                    variants_flat.push((variant, concept.concept_id.clone()));
                }
            });

            qb.push(
                " ON CONFLICT(concept_id) DO UPDATE SET
                    concept_title = excluded.concept_title,
                    tags = excluded.tags,
                    source_title = excluded.source_title,
                    source_url = excluded.source_url",
            );

            qb.build()
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }
    }

    let variants_chunk_size = 900 / 20; // safe max parameters (11 for insert, but let's be safe)
    let now_str = Utc::now().to_rfc3339();
    if !variants_flat.is_empty() {
        for chunk in variants_flat.chunks(variants_chunk_size) {
            let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
                "INSERT INTO recall_variants (
                    variant_id, concept_id, difficulty_level, scenario_prose, scenario_code_snippet,
                    hint, target_answer_prose, target_answer_code, common_trap, explanation,
                    due_date, stability, difficulty, elapsed_days, scheduled_days, reps, lapses, state, last_review
                 ) "
            );

            qb.push_values(chunk.iter(), |mut b, (variant, concept_id)| {
                // To insert custom parts, we need to push_bind for the parameterized fields and append literal SQL for defaults.
                // However, `push_values` separates row values with `,`, and expects all items inside `(...)` to be handled here.
                // Since `b` is a Separated object, we can push binds and manually push string segments.
                b.push_bind(&variant.variant_id)
                    .push_bind(concept_id)
                    .push_bind(&variant.difficulty)
                    .push_bind(&variant.scenario_prose)
                    .push_bind(&variant.scenario_code_snippet)
                    .push_bind(&variant.hint)
                    .push_bind(&variant.target_answer_prose)
                    .push_bind(&variant.target_answer_code)
                    .push_bind(&variant.common_trap)
                    .push_bind(&variant.explanation)
                    .push_bind(&now_str);

                b.push_unseparated(", 0.0, 0.0, 0, 0, 0, 0, 0, NULL");
            });

            qb.push(
                " ON CONFLICT(variant_id) DO UPDATE SET
                    difficulty_level = excluded.difficulty_level,
                    scenario_prose = excluded.scenario_prose,
                    scenario_code_snippet = excluded.scenario_code_snippet,
                    hint = excluded.hint,
                    target_answer_prose = excluded.target_answer_prose,
                    target_answer_code = excluded.target_answer_code,
                    common_trap = excluded.common_trap,
                    explanation = excluded.explanation",
            );

            qb.build()
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }
    }

    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn get_recall_concepts(pool: &SqlitePool) -> Result<Vec<RecallConcept>, String> {
    let concepts_rows = sqlx::query(
        "SELECT concept_id, concept_title, tags, source_title, source_url, is_starred, is_archived
         FROM recall_concepts WHERE is_archived = 0",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;

    if concepts_rows.is_empty() {
        return Ok(Vec::new());
    }

    // SQLite has a limit of 999 host parameters. We can chunk the IN clause.
    let mut variants_by_concept: std::collections::HashMap<String, Vec<RecallVariant>> =
        std::collections::HashMap::new();

    let concept_ids: Vec<String> = concepts_rows
        .iter()
        .map(|row| row.get("concept_id"))
        .collect();
    let chunks = concept_ids.chunks(900);

    for chunk in chunks {
        let params = format!("?{}", ", ?".repeat(chunk.len() - 1));
        let query_str = format!(
            "SELECT variant_id, concept_id, difficulty_level, scenario_prose, scenario_code_snippet,
                    hint, target_answer_prose, target_answer_code, common_trap, explanation,
                    due_date, stability, difficulty, elapsed_days, scheduled_days, reps, lapses, state, last_review, is_archived
             FROM recall_variants WHERE is_archived = 0 AND concept_id IN ({})",
            params
        );

        let mut query = sqlx::query(&query_str);
        for id in chunk {
            query = query.bind(id);
        }

        let variants_rows = query.fetch_all(pool).await.map_err(|e| e.to_string())?;

        for v_row in variants_rows {
            let concept_id: String = v_row.get("concept_id");

            let due_date_str: String = v_row.get("due_date");
            let due_date = DateTime::parse_from_rfc3339(&due_date_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            let last_review_str: Option<String> = v_row.get("last_review");
            let last_review = last_review_str.and_then(|s| {
                DateTime::parse_from_rfc3339(&s)
                    .map(|dt| dt.with_timezone(&Utc))
                    .ok()
            });

            let variant = RecallVariant {
                variant_id: v_row.get("variant_id"),
                concept_id: concept_id.clone(),
                difficulty_level: v_row.get("difficulty_level"),
                scenario_prose: v_row.get("scenario_prose"),
                scenario_code_snippet: v_row.get("scenario_code_snippet"),
                hint: v_row.get("hint"),
                target_answer_prose: v_row.get("target_answer_prose"),
                target_answer_code: v_row.get("target_answer_code"),
                common_trap: v_row.get("common_trap"),
                explanation: v_row.get("explanation"),
                due_date,
                stability: v_row.get("stability"),
                difficulty: v_row.get("difficulty"),
                elapsed_days: v_row.get::<i64, _>("elapsed_days") as u64,
                scheduled_days: v_row.get::<i64, _>("scheduled_days") as u64,
                reps: v_row.get::<i32, _>("reps") as u32,
                lapses: v_row.get::<i32, _>("lapses") as u32,
                state: v_row.get::<i32, _>("state") as u32,
                last_review,
                is_archived: v_row.get::<i32, _>("is_archived") != 0,
            };

            variants_by_concept
                .entry(concept_id)
                .or_default()
                .push(variant);
        }
    }

    let mut concepts = Vec::with_capacity(concepts_rows.len());

    for c_row in concepts_rows {
        let concept_id: String = c_row.get("concept_id");
        let concept_title: String = c_row.get("concept_title");
        let tags_str: String = c_row.get("tags");
        let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
        let source_title: Option<String> = c_row.get("source_title");
        let source_url: Option<String> = c_row.get("source_url");
        let is_starred: bool = c_row.get::<i32, _>("is_starred") != 0;
        let is_archived: bool = c_row.get::<i32, _>("is_archived") != 0;

        let variants = variants_by_concept.remove(&concept_id).unwrap_or_default();
        if variants.is_empty() {
            continue;
        }

        concepts.push(RecallConcept {
            concept_id,
            concept_title,
            tags,
            source_title,
            source_url,
            is_starred,
            is_archived,
            variants,
        });
    }

    Ok(concepts)
}

pub async fn export_recall_db_to_json(pool: &SqlitePool) -> Result<JsonImportSchema, String> {
    let concepts = get_recall_concepts(pool).await?;

    let mut source_title = None;
    let mut source_url = None;
    for c in &concepts {
        if c.source_title.is_some() || c.source_url.is_some() {
            source_title = c.source_title.clone();
            source_url = c.source_url.clone();
            break;
        }
    }

    let json_concepts = concepts
        .into_iter()
        .map(|c| {
            let json_variants = c
                .variants
                .into_iter()
                .map(|v| JsonVariant {
                    variant_id: v.variant_id,
                    difficulty: v.difficulty_level,
                    scenario_prose: v.scenario_prose,
                    scenario_code_snippet: v.scenario_code_snippet,
                    hint: v.hint,
                    target_answer_prose: v.target_answer_prose,
                    target_answer_code: v.target_answer_code,
                    common_trap: v.common_trap,
                    explanation: v.explanation,
                })
                .collect();

            JsonConcept {
                concept_id: c.concept_id,
                concept_title: c.concept_title,
                tags: c.tags,
                variants: json_variants,
            }
        })
        .collect();

    Ok(JsonImportSchema {
        metadata: Some(JsonMetadata {
            source_title,
            source_url,
        }),
        concepts: json_concepts,
    })
}

pub async fn get_due_recall_card(pool: &SqlitePool) -> Result<Option<RecallSessionCard>, String> {
    let now_str = Utc::now().to_rfc3339();

    // First, try to fetch a due card from a starred topic (Priority Pool)
    let starred_due_row = sqlx::query(
        "SELECT v.variant_id, v.concept_id, c.concept_title, c.tags, v.difficulty_level, 
                v.scenario_prose, v.scenario_code_snippet, v.hint, v.target_answer_prose, 
                v.target_answer_code, v.common_trap, v.explanation, c.source_title, c.source_url, 
                v.due_date, v.state
         FROM recall_variants v
         JOIN recall_concepts c ON v.concept_id = c.concept_id
         WHERE c.is_starred = 1 AND c.is_archived = 0 AND v.is_archived = 0 AND v.due_date <= ?
         ORDER BY RANDOM() LIMIT 1",
    )
    .bind(&now_str)
    .fetch_optional(pool)
    .await
    .map_err(|e| e.to_string())?;

    let due_row = match starred_due_row {
        Some(r) => Some(r),
        None => {
            // Fallback: fetch a due card from any topic (Global Pool)
            sqlx::query(
                "SELECT v.variant_id, v.concept_id, c.concept_title, c.tags, v.difficulty_level, 
                        v.scenario_prose, v.scenario_code_snippet, v.hint, v.target_answer_prose, 
                        v.target_answer_code, v.common_trap, v.explanation, c.source_title, c.source_url, 
                        v.due_date, v.state
                 FROM recall_variants v
                 JOIN recall_concepts c ON v.concept_id = c.concept_id
                 WHERE c.is_archived = 0 AND v.is_archived = 0 AND v.due_date <= ?
                 ORDER BY RANDOM() LIMIT 1"
            )
            .bind(&now_str)
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?
        }
    };

    let row = match due_row {
        Some(r) => Some(r),
        None => {
            // If still no due cards globally, fetch any random card
            sqlx::query(
                "SELECT v.variant_id, v.concept_id, c.concept_title, c.tags, v.difficulty_level, 
                        v.scenario_prose, v.scenario_code_snippet, v.hint, v.target_answer_prose, 
                        v.target_answer_code, v.common_trap, v.explanation, c.source_title, c.source_url, 
                        v.due_date, v.state
                 FROM recall_variants v
                 JOIN recall_concepts c ON v.concept_id = c.concept_id
                 WHERE c.is_archived = 0 AND v.is_archived = 0
                 ORDER BY RANDOM() LIMIT 1"
            )
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?
        }
    };

    if let Some(r) = row {
        let tags_str: String = r.get("tags");
        let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
        let due_date_str: String = r.get("due_date");
        let srs_due_date = DateTime::parse_from_rfc3339(&due_date_str)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());

        Ok(Some(RecallSessionCard {
            concept_id: r.get("concept_id"),
            concept_title: r.get("concept_title"),
            variant_id: r.get("variant_id"),
            tags,
            difficulty_level: r.get("difficulty_level"),
            scenario_prose: r.get("scenario_prose"),
            scenario_code_snippet: r.get("scenario_code_snippet"),
            hint: r.get("hint"),
            target_answer_prose: r.get("target_answer_prose"),
            target_answer_code: r.get("target_answer_code"),
            common_trap: r.get("common_trap"),
            explanation: r.get("explanation"),
            source_title: r.get("source_title"),
            source_url: r.get("source_url"),
            srs_due_date,
            srs_state: r.get::<i32, _>("state") as u32,
        }))
    } else {
        Ok(None)
    }
}

pub async fn toggle_concept_star(
    pool: &SqlitePool,
    concept_id: &str,
    is_starred: bool,
) -> Result<(), String> {
    let starred_val = if is_starred { 1 } else { 0 };
    sqlx::query("UPDATE recall_concepts SET is_starred = ? WHERE concept_id = ?")
        .bind(starred_val)
        .bind(concept_id)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn toggle_source_star(
    pool: &SqlitePool,
    source_title: Option<&str>,
    is_starred: bool,
) -> Result<(), String> {
    let starred_val = if is_starred { 1 } else { 0 };
    match source_title {
        Some(title) => {
            sqlx::query("UPDATE recall_concepts SET is_starred = ? WHERE source_title = ?")
                .bind(starred_val)
                .bind(title)
                .execute(pool)
                .await
                .map_err(|e| e.to_string())?;
        }
        None => {
            sqlx::query("UPDATE recall_concepts SET is_starred = ? WHERE source_title IS NULL")
                .bind(starred_val)
                .execute(pool)
                .await
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub async fn get_all_recall_variants(pool: &SqlitePool) -> Result<Vec<RecallSessionCard>, String> {
    let rows = sqlx::query(
        "SELECT v.variant_id, v.concept_id, c.concept_title, c.tags, v.difficulty_level, 
                v.scenario_prose, v.scenario_code_snippet, v.hint, v.target_answer_prose, 
                v.target_answer_code, v.common_trap, v.explanation, c.source_title, c.source_url, 
                v.due_date, v.state
         FROM recall_variants v
         JOIN recall_concepts c ON v.concept_id = c.concept_id
         WHERE c.is_archived = 0 AND v.is_archived = 0",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;

    let mut cards = Vec::with_capacity(rows.len());
    for r in rows {
        let tags_str: String = r.get("tags");
        let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
        let due_date_str: String = r.get("due_date");
        let srs_due_date = DateTime::parse_from_rfc3339(&due_date_str)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());

        cards.push(RecallSessionCard {
            concept_id: r.get("concept_id"),
            concept_title: r.get("concept_title"),
            variant_id: r.get("variant_id"),
            tags,
            difficulty_level: r.get("difficulty_level"),
            scenario_prose: r.get("scenario_prose"),
            scenario_code_snippet: r.get("scenario_code_snippet"),
            hint: r.get("hint"),
            target_answer_prose: r.get("target_answer_prose"),
            target_answer_code: r.get("target_answer_code"),
            common_trap: r.get("common_trap"),
            explanation: r.get("explanation"),
            source_title: r.get("source_title"),
            source_url: r.get("source_url"),
            srs_due_date,
            srs_state: r.get::<i32, _>("state") as u32,
        });
    }

    Ok(cards)
}
