use crate::core::models::{JsonConcept, JsonImportSchema, JsonMetadata, JsonVariant};
use sha2::{Digest, Sha256};

#[derive(Debug, Default)]
struct PalaceHeader {
    title: String,
    life_arena: Option<String>,
    physical_location: Option<String>,
    anime_arc: Option<String>,
    emblem: Option<String>,
    source: Option<String>,
}

#[derive(Debug, Default)]
struct ActDraft {
    heading: String,
    trigger: Option<String>,
    flash_image: Option<String>,
    mini_beats: Option<String>,
    next_move: Option<String>,
}

/// Compiles a Memory Palace / Anime-Arc Markdown encoding into Kodon's `JsonImportSchema`.
pub fn parse_encoding_markdown(markdown: &str) -> Result<JsonImportSchema, String> {
    let mut header = PalaceHeader::default();
    let mut acts: Vec<ActDraft> = Vec::new();
    let mut current_act: Option<ActDraft> = None;

    for raw_line in markdown.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line == "---" {
            continue;
        }

        if let Some(title) = line.strip_prefix("# ") {
            if header.title.is_empty() {
                header.title = title.trim().to_string();
            }
            continue;
        }

        if let Some(heading) = line.strip_prefix("## ") {
            if let Some(act) = current_act.take() {
                acts.push(act);
            }
            current_act = Some(ActDraft {
                heading: heading.trim().to_string(),
                ..Default::default()
            });
            continue;
        }

        if let Some((key, val)) = parse_labeled_bullet(line) {
            if let Some(act) = current_act.as_mut() {
                assign_act_field(act, &key, val);
            } else {
                assign_header_field(&mut header, &key, val);
            }
        }
    }

    if let Some(act) = current_act.take() {
        acts.push(act);
    }

    build_import_schema(header, acts)
}

fn parse_labeled_bullet(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("- ")?.trim();
    let after_bold = rest.strip_prefix("**")?;
    let end_bold = after_bold.find("**")?;
    let raw_key = &after_bold[..end_bold];
    let after_key = after_bold[end_bold + 2..].trim();

    let (key, val) = if let Some(stripped) = raw_key.strip_suffix(':') {
        (stripped, after_key)
    } else {
        let stripped = after_key.strip_prefix(':')?;
        (raw_key, stripped.trim())
    };

    Some((key.trim().to_ascii_lowercase(), val.trim().to_string()))
}

fn assign_header_field(header: &mut PalaceHeader, key: &str, val: String) {
    if key.starts_with("life arena") {
        header.life_arena = Some(val);
    } else if key.starts_with("physical location") {
        header.physical_location = Some(val);
    } else if key.starts_with("anime arc") {
        header.anime_arc = Some(val);
    } else if key.starts_with("emblem") {
        header.emblem = Some(val);
    } else if key.starts_with("source") {
        header.source = Some(val);
    }
}

fn assign_act_field(act: &mut ActDraft, key: &str, val: String) {
    match key {
        "trigger" => act.trigger = Some(val),
        "flash image" => act.flash_image = Some(val),
        "mini beats" => act.mini_beats = Some(val),
        "move" => act.next_move = Some(val),
        _ => {}
    }
}

fn build_import_schema(
    header: PalaceHeader,
    acts: Vec<ActDraft>,
) -> Result<JsonImportSchema, String> {
    if header.title.is_empty() {
        return Err("Missing '# Title' heading in encoding markdown.".to_string());
    }
    if acts.is_empty() {
        return Err("No '## Act ...' sections found in encoding markdown.".to_string());
    }

    let id_seed = header.source.as_deref().unwrap_or(&header.title);
    let concept_id = format!("palace-{}", short_hash(id_seed));

    let mut tags = Vec::new();
    if let Some(arena) = &header.life_arena {
        tags.push(arena.clone());
    }
    if let Some(arc) = &header.anime_arc {
        tags.push(arc.clone());
    }
    if let Some(emblem) = &header.emblem {
        tags.push(emblem.clone());
    }

    let variants = acts
        .into_iter()
        .enumerate()
        .map(|(idx, act)| compile_act_variant(&concept_id, &header, idx + 1, act))
        .collect::<Result<Vec<_>, _>>()?;

    let source_title = header
        .life_arena
        .clone()
        .map(|arena| format!("Memory Palace · {}", arena))
        .or_else(|| Some("Memory Palace".to_string()));

    Ok(JsonImportSchema {
        metadata: Some(JsonMetadata {
            source_title,
            source_url: None,
        }),
        concepts: vec![JsonConcept {
            concept_id,
            concept_title: header.title,
            tags,
            variants,
        }],
    })
}

fn compile_act_variant(
    concept_id: &str,
    _header: &PalaceHeader,
    act_num: usize,
    act: ActDraft,
) -> Result<JsonVariant, String> {
    let trigger = act.trigger.ok_or_else(|| {
        format!(
            "Act '{}' is missing required '**Trigger:**' field.",
            act.heading
        )
    })?;
    let next_move = act.next_move.ok_or_else(|| {
        format!(
            "Act '{}' is missing required '**Move:**' field.",
            act.heading
        )
    })?;

    let hint = act.flash_image.unwrap_or_default();

    let target_answer_prose = match act.mini_beats {
        Some(beats) if !beats.is_empty() => {
            format!("**Mini Beats:** {}\n\n**Move:** {}", beats, next_move)
        }
        _ => format!("**Move:** {}", next_move),
    };

    Ok(JsonVariant {
        variant_id: format!("{}-act-{}", concept_id, act_num),
        difficulty: "Palace".to_string(),
        scenario_prose: trigger,
        scenario_code_snippet: None,
        hint,
        target_answer_prose,
        target_answer_code: None,
        common_trap: String::new(),
        explanation: String::new(),
    })
}

fn short_hash(seed: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(seed.as_bytes());
    let digest = hasher.finalize();
    digest[..6].iter().map(|b| format!("{:02x}", b)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_ENCODING: &str = r#"# Being Ambitious with AI — Rasenshuriken at the Playground Steps

- **Life Arena:** `AI` (`vault/index.json` -> `ai-playground`)
- **Physical Location (Real World):** Childhood Playground — **Locus 1: Steps beside the basketball court** *(plus adjacent clearing)*
- **Anime Arc:** *Naruto Shippuden* — **Wind Release: Rasenshuriken Training**
- **Emblem:** Rasenshuriken
- **Source:** `raw-cases/inbox/felix-rieseberg-how-to-be-more-ambitious.md`

---

## Act 1 · The Steps — Aim Beyond the Leaf *(Set the Target)*
- **Trigger:** About to ask AI for a small, mundane task—or playing it safe.
- **Flash Image:** Roaring **Rasenshuriken** on the basketball-court steps + **Kakashi** holding up fingers.
- **Mini Beats:** **Altitude** (goal beyond the goal) • **Depth** (unreasonable timeline).
- **Move:** *"Am I cutting a leaf or building the Rasenshuriken?"* — Refuse the small tweak; aim at the S-rank outcome.

## Act 4 · The Clash — Force the Shredded Sleeve *(Prove It)*
- **Trigger:** AI says *"this looks great!"* or you're about to ship without real validation.
- **Flash Image:** 3-clone **Rasenshuriken** slams into **Kakashi's bare Rasengan**.
- **Mini Beats:** **Outside judge** (physical proof that cannot be faked; zero self-grading).
- **Move:** *"No self-grading. What's the shredded sleeve?"* — Force an external, unfakeable test before calling it done.
"#;

    #[test]
    fn parses_memory_palace_markdown_into_concepts_and_variants() {
        let schema = parse_encoding_markdown(SAMPLE_ENCODING).expect("should parse sample");
        assert_eq!(schema.concepts.len(), 1);
        let concept = &schema.concepts[0];
        assert_eq!(
            concept.concept_title,
            "Being Ambitious with AI — Rasenshuriken at the Playground Steps"
        );
        assert_eq!(concept.variants.len(), 2);

        let v1 = &concept.variants[0];
        assert_eq!(
            v1.scenario_prose,
            "About to ask AI for a small, mundane task—or playing it safe."
        );
        assert_eq!(
            v1.hint,
            "Roaring **Rasenshuriken** on the basketball-court steps + **Kakashi** holding up fingers."
        );
        assert_eq!(
            v1.target_answer_prose,
            "**Mini Beats:** **Altitude** (goal beyond the goal) • **Depth** (unreasonable timeline).\n\n**Move:** *\"Am I cutting a leaf or building the Rasenshuriken?\"* — Refuse the small tweak; aim at the S-rank outcome."
        );
        assert!(v1.explanation.is_empty());
    }

    #[test]
    fn generates_deterministic_ids_across_reimports() {
        let first = parse_encoding_markdown(SAMPLE_ENCODING).unwrap();
        let second = parse_encoding_markdown(SAMPLE_ENCODING).unwrap();
        assert_eq!(first.concepts[0].concept_id, second.concepts[0].concept_id);
        assert_eq!(
            first.concepts[0].variants[0].variant_id,
            second.concepts[0].variants[0].variant_id
        );
    }

    #[test]
    fn errors_when_missing_title_or_acts() {
        assert!(parse_encoding_markdown("- **Trigger:** foo").is_err());
        assert!(parse_encoding_markdown("# Only Title").is_err());
    }
}
