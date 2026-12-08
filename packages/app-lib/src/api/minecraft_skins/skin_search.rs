//! Skin search for the offline wardrobe.
//!
//! Resolves a player nickname, a UUID, a NameMC skin link or a direct texture
//! URL into a downloadable skin. All requests run in Rust so the webview does
//! not run into CORS restrictions.

use std::time::Duration;

use anyhow::{Context, bail};
use base64::Engine;
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use super::{Bytes, MinecraftSkinVariant, png_util};
use crate::util::fetch::INSECURE_REQWEST_CLIENT;
use crate::ErrorKind;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
    AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

/// A skin found by the offline wardrobe search.
#[derive(Debug, Clone, Serialize)]
pub struct SkinSearchResult {
    /// Stable identifier of the result, used as a list key in the UI.
    pub id: String,
    /// Player name, or a label when the source has no player name.
    pub name: String,
    /// The skin texture as a PNG data URL.
    pub texture: String,
    /// The arm model detected for the texture.
    pub variant: MinecraftSkinVariant,
    /// Where the texture came from: `mojang`, `namemc` or `url`.
    pub source: String,
}

#[derive(Deserialize)]
struct MojangNameLookup {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct MojangProfile {
    name: String,
    #[serde(default)]
    properties: Vec<MojangProperty>,
}

#[derive(Deserialize)]
struct MojangProperty {
    name: String,
    value: String,
}

#[derive(Deserialize)]
struct TexturePayload {
    textures: TextureMap,
}

#[derive(Deserialize)]
struct TextureMap {
    #[serde(rename = "SKIN")]
    skin: Option<TextureEntry>,
}

#[derive(Deserialize)]
struct TextureEntry {
    url: String,
    #[serde(default)]
    metadata: Option<TextureMetadata>,
}

#[derive(Deserialize)]
struct TextureMetadata {
    #[serde(default)]
    model: Option<String>,
}

/// Searches for a skin by player nickname, UUID, NameMC skin link or texture
/// URL and returns it as a ready-to-save PNG data URL.
#[tracing::instrument]
pub async fn search_skins(
    query: String,
) -> crate::Result<Vec<SkinSearchResult>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }

    if let Some(url) = parse_web_url(query) {
        return Ok(vec![resolve_url(&url).await?]);
    }

    if is_uuid_like(query) {
        let uuid = normalized_uuid(query);
        let skin = match resolve_mojang_profile(&uuid, query).await {
            Ok(skin) => skin,
            Err(error) => match resolve_namemc_skin_id(&uuid).await {
                Ok(skin) => skin,
                Err(_) => return Err(error),
            },
        };
        return Ok(vec![skin]);
    }

    if is_hex(query, 64) {
        return Ok(vec![resolve_namemc_texture(query).await?]);
    }

    if is_nickname(query) {
        let skin = match resolve_mojang_name(query).await {
            Ok(skin) => skin,
            Err(error) => {
                if query.len() >= 8
                    && query.chars().all(|c| c.is_ascii_hexdigit())
                {
                    match resolve_namemc_skin_id(query).await {
                        Ok(skin) => skin,
                        Err(_) => return Err(error),
                    }
                } else {
                    return Err(error);
                }
            }
        };
        return Ok(vec![skin]);
    }

    if (8..=32).contains(&query.len())
        && query.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Ok(vec![resolve_namemc_skin_id(query).await?]);
    }

    bail!(ErrorKind::InputError(
        "enter a player nickname or a NameMC skin link".to_string()
    ));
}

fn parse_web_url(query: &str) -> Option<Url> {
    if let Ok(url) = Url::parse(query) {
        if matches!(url.scheme(), "http" | "https") && url.host_str().is_some()
        {
            return Some(url);
        }
    }

    query
        .starts_with("www.")
        .then(|| Url::parse(&format!("https://{query}")).ok())
        .flatten()
}

fn is_uuid_like(query: &str) -> bool {
    (query.len() == 32
        && query.chars().all(|c| c.is_ascii_hexdigit()))
        || Uuid::parse_str(query).is_ok()
}

fn normalized_uuid(query: &str) -> String {
    query
        .chars()
        .filter(|c| *c != '-')
        .collect::<String>()
        .to_ascii_lowercase()
}

fn is_hex(value: &str, len: usize) -> bool {
    value.len() == len && value.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_nickname(query: &str) -> bool {
    (3..=16).contains(&query.len())
        && query.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

async fn resolve_url(url: &Url) -> crate::Result<SkinSearchResult> {
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    if host == "namemc.com" || host.ends_with(".namemc.com") {
        let path = url.path();

        if let Some(hash) = path.strip_prefix("/texture/") {
            let hash = hash.trim_end_matches(".png").trim_end_matches('/');
            if !hash.is_empty() {
                return resolve_namemc_texture(hash).await;
            }
        }

        if let Some(id) = path.strip_prefix("/skin/") {
            let id = id.trim_end_matches('/');
            if !id.is_empty() {
                return resolve_namemc_skin_id(id).await;
            }
        }

        bail!(ErrorKind::InputError(
            "unsupported NameMC link".to_string()
        ));
    }

    let name = url
        .path_segments()
        .and_then(|segments| segments.last())
        .map(|segment| segment.trim_end_matches(".png").to_string())
        .filter(|segment| !segment.is_empty())
        .unwrap_or_else(|| "Skin".to_string());

    let bytes = request_bytes(url.as_str(), false).await?;
    make_result(
        format!("url:{}", name.to_ascii_lowercase()),
        name,
        bytes,
        MinecraftSkinVariant::Classic,
        "url",
    )
}

async fn resolve_mojang_name(name: &str) -> crate::Result<SkinSearchResult> {
    let url = format!("https://api.mojang.com/users/profiles/minecraft/{name}");
    let Some(bytes) = request_optional_bytes(&url, false).await? else {
        bail!(ErrorKind::InputError(format!(
            "player \"{name}\" was not found"
        )));
    };

    let lookup: MojangNameLookup = serde_json::from_slice(&bytes)?;
    resolve_mojang_profile(&lookup.id, &lookup.name).await
}

async fn resolve_mojang_profile(
    uuid: &str,
    fallback_name: &str,
) -> crate::Result<SkinSearchResult> {
    let url = format!(
        "https://sessionserver.mojang.com/session/minecraft/profile/{uuid}"
    );
    let Some(bytes) = request_optional_bytes(&url, false).await? else {
        bail!(ErrorKind::InputError(format!(
            "player \"{fallback_name}\" was not found"
        )));
    };

    let profile: MojangProfile = serde_json::from_slice(&bytes)?;
    let textures = profile
        .properties
        .iter()
        .find(|property| property.name == "textures")
        .ok_or_else(|| {
            ErrorKind::InputError("player has no skin".to_string())
        })?;

    let decoded = base64::engine::general_purpose::STANDARD
        .decode(textures.value.as_bytes())
        .map_err(|_| {
            ErrorKind::InputError(
                "Mojang returned invalid skin data".to_string(),
            )
        })?;
    let payload: TexturePayload = serde_json::from_slice(&decoded)?;
    let skin = payload
        .textures
        .skin
        .ok_or_else(|| ErrorKind::InputError("player has no skin".to_string()))?;

    let texture_bytes = request_bytes(&skin.url, false).await?;
    let variant = if skin
        .metadata
        .and_then(|metadata| metadata.model)
        .is_some_and(|model| model.eq_ignore_ascii_case("slim"))
    {
        MinecraftSkinVariant::Slim
    } else {
        MinecraftSkinVariant::Classic
    };

    make_result(
        format!("mojang:{}", profile.name.to_ascii_lowercase()),
        profile.name,
        texture_bytes,
        variant,
        "mojang",
    )
}

async fn resolve_namemc_skin_id(id: &str) -> crate::Result<SkinSearchResult> {
    let page = format!("https://namemc.com/skin/{id}");
    let html = request_text(&page, true).await?;
    let texture_id = extract_namemc_texture_id(&html).ok_or_else(|| {
        ErrorKind::InputError("the skin was not found on NameMC".to_string())
    })?;

    resolve_namemc_texture(&texture_id).await
}

async fn resolve_namemc_texture(
    hash: &str,
) -> crate::Result<SkinSearchResult> {
    let url = format!("https://namemc.com/texture/{hash}.png");
    let bytes = request_bytes(&url, true).await?;

    make_result(
        format!("namemc:{}", hash.to_ascii_lowercase()),
        "NameMC".to_string(),
        bytes,
        MinecraftSkinVariant::Classic,
        "namemc",
    )
}

/// Finds the texture hash in a NameMC skin page (`namemc.com/texture/<hash>.png`).
fn extract_namemc_texture_id(html: &str) -> Option<String> {
    const NEEDLE: &str = "namemc.com/texture/";

    let mut best: Option<String> = None;
    let mut rest = html;
    while let Some(index) = rest.find(NEEDLE) {
        rest = &rest[index + NEEDLE.len()..];
        let hash: String =
            rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        if hash.len() >= 32
            && best.as_ref().map_or(true, |best| hash.len() > best.len())
        {
            best = Some(hash);
        }
    }

    best
}

fn make_result(
    id: String,
    name: String,
    bytes: Bytes,
    variant: MinecraftSkinVariant,
    source: &str,
) -> crate::Result<SkinSearchResult> {
    png_util::dimensions(&bytes).context(ErrorKind::InvalidSkinTexture)?;

    let texture = png_util::blob_to_data_url(&bytes)
        .map(|url| url.to_string())
        .context(ErrorKind::InvalidSkinTexture)?;

    Ok(SkinSearchResult {
        id,
        name,
        texture,
        variant,
        source: source.to_string(),
    })
}

fn build_request(url: &str, browser_ua: bool) -> reqwest::RequestBuilder {
    let request = INSECURE_REQWEST_CLIENT.get(url).timeout(REQUEST_TIMEOUT);

    if browser_ua {
        request
            .header(reqwest::header::USER_AGENT, BROWSER_USER_AGENT)
            .header(
                reqwest::header::ACCEPT,
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
    } else {
        request
    }
}

async fn request_optional_bytes(
    url: &str,
    browser_ua: bool,
) -> crate::Result<Option<Bytes>> {
    let response = build_request(url, browser_ua).send().await?;

    if matches!(response.status().as_u16(), 204 | 404) {
        return Ok(None);
    }

    let bytes = response.error_for_status()?.bytes().await?;
    if bytes.len() > MAX_RESPONSE_BYTES {
        bail!(ErrorKind::InputError("response is too large".to_string()));
    }

    Ok(Some(bytes))
}

async fn request_bytes(
    url: &str,
    browser_ua: bool,
) -> crate::Result<Bytes> {
    let bytes = build_request(url, browser_ua)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;

    if bytes.len() > MAX_RESPONSE_BYTES {
        bail!(ErrorKind::InputError("response is too large".to_string()));
    }

    Ok(bytes)
}

async fn request_text(
    url: &str,
    browser_ua: bool,
) -> crate::Result<String> {
    let response = build_request(url, browser_ua)
        .send()
        .await?
        .error_for_status()?;

    if response
        .content_length()
        .is_some_and(|len| len as usize > MAX_RESPONSE_BYTES)
    {
        bail!(ErrorKind::InputError("response is too large".to_string()));
    }

    let text = response.text().await?;
    if text.len() > MAX_RESPONSE_BYTES {
        bail!(ErrorKind::InputError("response is too large".to_string()));
    }

    Ok(text)
}
