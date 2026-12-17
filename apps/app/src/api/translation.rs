use crate::api::Result;
use reqwest::Client;
use serde_json::Value;
use std::time::Duration;

pub fn init<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("translation")
        .invoke_handler(tauri::generate_handler![translate_texts])
        .build()
}

const GOOGLE_TRANSLATE_URL: &str =
    "https://translate.googleapis.com/translate_a/single";
const SEPARATOR_PREFIX: &str = "__KUMO_SEP_";
const MAX_BATCH_CHARS: usize = 3500;
const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
    AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

fn extract_translation(data: &Value) -> String {
    data.get(0)
        .and_then(Value::as_array)
        .map(|segments| {
            segments
                .iter()
                .map(|segment| {
                    segment.get(0).and_then(Value::as_str).unwrap_or_default()
                })
                .collect::<String>()
        })
        .unwrap_or_default()
}

async fn request_translation(
    client: &Client,
    target_lang: &str,
    text: &str,
) -> Result<String> {
    let response = client
        .get(GOOGLE_TRANSLATE_URL)
        .query(&[
            ("client", "gtx"),
            ("sl", "auto"),
            ("tl", target_lang),
            ("dt", "t"),
            ("q", text),
        ])
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(anyhow::anyhow!(
            "Translation request failed with status {}",
            response.status()
        )
        .into());
    }

    let data: Value = response.json().await?;
    Ok(extract_translation(&data))
}

/// Splits a batched translation back into per-item results by locating the
/// `__KUMO_SEP_<index>__` markers in order. Returns `None` when the markers do
/// not line up, in which case the caller falls back to single-item requests.
fn split_batched_translation(
    translated: &str,
    count: usize,
) -> Option<Vec<String>> {
    let mut parts = Vec::with_capacity(count);
    let mut last = 0usize;
    let mut expected = 0usize;

    for (index, _) in translated.match_indices(SEPARATOR_PREFIX) {
        let after = &translated[index + SEPARATOR_PREFIX.len()..];
        let digit_len = after
            .bytes()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if digit_len == 0 || !after[digit_len..].starts_with("__") {
            continue;
        }
        let marker_index: usize = after[..digit_len].parse().ok()?;
        if marker_index != expected {
            return None;
        }
        parts.push(translated[last..index].to_string());
        last = index + SEPARATOR_PREFIX.len() + digit_len + 2;
        expected += 1;
    }

    if expected != count {
        return None;
    }
    parts.push(translated[last..].to_string());
    Some(parts)
}

async fn translate_each(
    client: &Client,
    target_lang: &str,
    texts: &[String],
    batch: &[usize],
    results: &mut [String],
) {
    for &index in batch {
        match request_translation(client, target_lang, &texts[index]).await {
            Ok(translated) => {
                let trimmed = translated.trim().to_string();
                if !trimmed.is_empty() {
                    results[index] = trimmed;
                }
            }
            Err(error) => {
                tracing::warn!("Failed to translate text: {error:?}");
            }
        }
    }
}

/// Translates a batch of plain-text strings through the free Google
/// Translate `gtx` endpoint. Short strings are joined into a single request
/// using `__KUMO_SEP_<n>__` markers; any batch whose markers do not survive
/// translation is retried one string at a time. Returns a vector aligned
/// with the input; untranslatable entries keep their original text.
#[tauri::command]
pub async fn translate_texts(
    texts: Vec<String>,
    target_lang: String,
) -> Result<Vec<String>> {
    let mut results = texts.clone();
    let target_lang = target_lang.trim().to_lowercase();

    if target_lang.is_empty()
        || target_lang == "en"
        || target_lang.starts_with("en-")
    {
        return Ok(results);
    }

    let pending: Vec<usize> = texts
        .iter()
        .enumerate()
        .filter(|(_, text)| !text.trim().is_empty())
        .map(|(index, _)| index)
        .collect();

    if pending.is_empty() {
        return Ok(results);
    }

    let client = Client::builder()
        .user_agent(BROWSER_USER_AGENT)
        .timeout(Duration::from_secs(20))
        .build()?;

    let mut batches: Vec<Vec<usize>> = Vec::new();
    let mut current_batch: Vec<usize> = Vec::new();
    let mut current_length = 0usize;

    for &index in &pending {
        let length = texts[index].len();
        if !current_batch.is_empty()
            && current_length + length > MAX_BATCH_CHARS
        {
            batches.push(std::mem::take(&mut current_batch));
            current_length = 0;
        }
        current_batch.push(index);
        current_length += length;
    }
    if !current_batch.is_empty() {
        batches.push(current_batch);
    }

    for batch in batches {
        let joined = batch
            .iter()
            .enumerate()
            .map(|(position, &index)| {
                format!(
                    "{}\n{}{}__\n",
                    texts[index], SEPARATOR_PREFIX, position
                )
            })
            .collect::<String>();

        match request_translation(&client, &target_lang, &joined).await {
            Ok(translated) => {
                match split_batched_translation(&translated, batch.len()) {
                    Some(parts) => {
                        for (position, &index) in batch.iter().enumerate() {
                            if let Some(value) = parts
                                .get(position)
                                .map(|part| part.trim().to_string())
                                .filter(|part| !part.is_empty())
                            {
                                results[index] = value;
                            }
                        }
                    }
                    None => {
                        translate_each(
                            &client,
                            &target_lang,
                            &texts,
                            &batch,
                            &mut results,
                        )
                        .await;
                    }
                }
            }
            Err(error) => {
                tracing::warn!(
                    "Batched translation failed, retrying per item: {error:?}"
                );
                translate_each(
                    &client,
                    &target_lang,
                    &texts,
                    &batch,
                    &mut results,
                )
                .await;
            }
        }
    }

    Ok(results)
}
