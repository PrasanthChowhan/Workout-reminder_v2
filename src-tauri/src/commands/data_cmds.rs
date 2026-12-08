use crate::core::models::{DailyQuestionStatus, JsonImportSchema, RecallConcept};
use crate::core::state::AppState;
use crate::utils::db;
use serde_json::Value;
use tauri::Manager;

#[tauri::command]
pub async fn import_recall_json(
    app: tauri::AppHandle,
    json_str: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let data: JsonImportSchema =
        serde_json::from_str(&json_str).map_err(|e| format!("Invalid JSON format: {}", e))?;
    db::import_recall_json_to_db(&state.db_pool, data).await?;

    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }

    Ok(())
}

#[tauri::command]
pub async fn import_recall_markdown(
    app: tauri::AppHandle,
    markdown_str: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let data = crate::core::encoding_parser::parse_encoding_markdown(&markdown_str)?;
    db::import_recall_json_to_db(&state.db_pool, data).await?;
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }
    Ok(())
}

#[tauri::command]
pub async fn export_recall_json(
    state: tauri::State<'_, AppState>,
) -> Result<JsonImportSchema, String> {
    db::export_recall_db_to_json(&state.db_pool).await
}

#[tauri::command]
pub async fn get_recall_concepts(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<RecallConcept>, String> {
    db::get_recall_concepts(&state.db_pool).await
}

#[tauri::command]
pub async fn update_variant_srs(
    app: tauri::AppHandle,
    variant_id: String,
    rating: u32,
    reference_id: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    db::update_variant_srs(&state.db_pool, &variant_id, rating, reference_id.as_deref()).await?;

    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }

    Ok(())
}

#[tauri::command]
pub async fn update_track_metadata(
    app: tauri::AppHandle,
    track_id: String,
    metadata: Value,
    state: tauri::State<'_, AppState>,
) -> Result<crate::core::models::AppConfig, String> {
    db::update_track_meta(&state.db_pool, &track_id, metadata).await?;

    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }

    let updated_config = db::load_app_config(&state.db_pool).await?;
    Ok(updated_config)
}

#[tauri::command]
pub async fn update_stretch_metadata(
    app: tauri::AppHandle,
    stretch_name: String,
    metadata: Value,
    state: tauri::State<'_, AppState>,
) -> Result<crate::core::models::AppConfig, String> {
    db::update_stretch_meta(&state.db_pool, &stretch_name, metadata).await?;

    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }

    let updated_config = db::load_app_config(&state.db_pool).await?;
    Ok(updated_config)
}

#[tauri::command]
pub async fn get_statistics(
    state: tauri::State<'_, AppState>,
) -> Result<crate::core::models::StatisticsPayload, String> {
    db::get_statistics(&state.db_pool).await
}

#[tauri::command]
pub async fn check_daily_question_status(
    state: tauri::State<'_, AppState>,
) -> Result<DailyQuestionStatus, String> {
    let settings = db::load_settings(&state.db_pool).await?;
    let local_date =
        crate::utils::time::logical_date(chrono::Local::now(), settings.day_start_time)
            .format("%Y-%m-%d")
            .to_string();
    let answered_today = db::check_daily_question_answered(&state.db_pool, &local_date).await?;

    Ok(DailyQuestionStatus {
        enabled: settings.daily_prompt_enabled,
        answered_today,
        question: settings.daily_prompt,
    })
}

#[tauri::command]
pub async fn submit_daily_question_response(
    app: tauri::AppHandle,
    response: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let settings = db::load_settings(&state.db_pool).await?;
    let local_date =
        crate::utils::time::logical_date(chrono::Local::now(), settings.day_start_time)
            .format("%Y-%m-%d")
            .to_string();
    db::insert_daily_question_response(&state.db_pool, &local_date, &response).await?;

    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }

    Ok(())
}

#[tauri::command]
pub async fn toggle_concept_star(
    app: tauri::AppHandle,
    concept_id: String,
    is_starred: bool,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    db::toggle_concept_star(&state.db_pool, &concept_id, is_starred).await?;

    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }

    Ok(())
}

#[tauri::command]
pub async fn toggle_source_star(
    app: tauri::AppHandle,
    source_title: Option<String>,
    is_starred: bool,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    db::toggle_source_star(&state.db_pool, source_title.as_deref(), is_starred).await?;

    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }

    Ok(())
}

#[tauri::command]
pub async fn set_variant_archived(
    app: tauri::AppHandle,
    variant_id: String,
    is_archived: bool,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    db::set_variant_archived(&state.db_pool, &variant_id, is_archived).await?;
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }
    Ok(())
}

#[tauri::command]
pub async fn set_concept_archived(
    app: tauri::AppHandle,
    concept_id: String,
    is_archived: bool,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    db::set_concept_archived(&state.db_pool, &concept_id, is_archived).await?;
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }
    Ok(())
}

#[tauri::command]
pub async fn set_source_archived(
    app: tauri::AppHandle,
    source_title: Option<String>,
    is_archived: bool,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    db::set_source_archived(&state.db_pool, source_title.as_deref(), is_archived).await?;
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }
    Ok(())
}

#[tauri::command]
pub async fn get_archived_recall_concepts(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<RecallConcept>, String> {
    db::get_archived_recall_concepts(&state.db_pool).await
}

#[tauri::command]
pub async fn delete_variant_permanently(
    app: tauri::AppHandle,
    variant_id: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    db::delete_variant_permanently(&state.db_pool, &variant_id).await?;
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_concept_permanently(
    app: tauri::AppHandle,
    concept_id: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    db::delete_concept_permanently(&state.db_pool, &concept_id).await?;
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = crate::core::sync::mark_local_state_dirty(&dir);
    }
    Ok(())
}

#[tauri::command]
pub async fn get_all_recall_variants(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<crate::core::models::RecallSessionCard>, String> {
    db::get_all_recall_variants(&state.db_pool).await
}
