use crate::analytics::{self, AppEventType};
use crate::state::{CacheBehaviour, CachedEntry};
use crate::util::fetch::{FetchSemaphore, fetch_advanced};
use anyhow::anyhow;
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use chrono::{DateTime, Duration, TimeZone, Utc};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

const SUPABASE_JWT_PREFIX: &str = "eyJ";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ModrinthCredentials {
    pub session: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    pub expires: DateTime<Utc>,
    pub user_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    pub active: bool,
}

impl ModrinthCredentials {
    pub fn is_supabase_jwt(&self) -> bool {
        is_supabase_jwt(&self.session)
    }

    fn from_row(row: &sqlx::sqlite::SqliteRow) -> Self {
        Self {
            session: row.get("session_id"),
            refresh_token: row.try_get("refresh_token").ok().flatten(),
            expires: Utc
                .timestamp_opt(row.get("expires"), 0)
                .single()
                .unwrap_or_else(Utc::now),
            user_id: row.get("id"),
            username: row.try_get("username").ok().flatten(),
            email: row.try_get("email").ok().flatten(),
            avatar_url: row.try_get("avatar_url").ok().flatten(),
            active: row
                .try_get::<i64, _>("active")
                .map(|value| value == 1)
                .unwrap_or(false),
        }
    }

    pub async fn get_and_refresh(
        exec: impl sqlx::Executor<'_, Database = sqlx::Sqlite> + Copy,
        semaphore: &FetchSemaphore,
    ) -> crate::Result<Option<Self>> {
        let creds = Self::get_active(exec).await?;

        if let Some(mut creds) = creds {
            if creds.is_supabase_jwt() {
                return Ok(Some(creds));
            }

            if creds.expires < Utc::now() {
                #[derive(Deserialize)]
                struct Session {
                    session: String,
                }

                let resp = fetch_advanced(
                    Method::POST,
                    concat!(env!("MODRINTH_API_URL"), "session/refresh"),
                    None,
                    None,
                    Some(("Authorization", &*creds.session)),
                    None,
                    None,
                    Some("/v2/session/refresh"),
                    semaphore,
                    exec,
                )
                .await
                .ok()
                .and_then(|resp| serde_json::from_slice::<Session>(&resp).ok());

                if let Some(value) = resp {
                    creds.session = value.session;
                    creds.expires = Utc::now() + Duration::weeks(2);
                    creds.upsert(exec).await?;

                    Ok(Some(creds))
                } else {
                    Self::remove(&creds.user_id, exec).await?;

                    analytics::add_event(
                        "Generic",
                        AppEventType::ModrinthSignOut {
                            is_refresh_failed: true,
                        },
                    );

                    Ok(None)
                }
            } else {
                Ok(Some(creds))
            }
        } else {
            Ok(None)
        }
    }

    pub async fn get_active(
        exec: impl sqlx::Executor<'_, Database = sqlx::Sqlite>,
    ) -> crate::Result<Option<Self>> {
        let res = sqlx::query(
            "
            SELECT
                id, active, session_id, expires, refresh_token, username, email, avatar_url
            FROM modrinth_users
            WHERE active = TRUE
            ",
        )
        .fetch_optional(exec)
        .await?;

        Ok(res.as_ref().map(Self::from_row))
    }

    pub async fn get_active_user_id(
        exec: impl sqlx::Executor<'_, Database = sqlx::Sqlite>,
    ) -> crate::Result<Option<String>> {
        Ok(Self::get_active(exec)
            .await?
            .map(|credentials| credentials.user_id))
    }

    pub async fn get_all(
        exec: impl sqlx::Executor<'_, Database = sqlx::Sqlite>,
    ) -> crate::Result<Vec<Self>> {
        let res = sqlx::query(
            "
            SELECT
                id, active, session_id, expires, refresh_token, username, email, avatar_url
            FROM modrinth_users
            ORDER BY rowid
            ",
        )
        .fetch_all(exec)
        .await?;

        Ok(res.iter().map(Self::from_row).collect())
    }

    pub async fn upsert(
        &self,
        exec: impl sqlx::Executor<'_, Database = sqlx::Sqlite> + Copy,
    ) -> crate::Result<()> {
        let expires = self.expires.timestamp();

        if self.active {
            Self::deactivate_all(exec).await?;
        }

        sqlx::query(
            "
            INSERT INTO modrinth_users (id, active, session_id, expires, refresh_token, username, email, avatar_url)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT (id) DO UPDATE SET
                active = excluded.active,
                session_id = excluded.session_id,
                expires = excluded.expires,
                refresh_token = excluded.refresh_token,
                username = excluded.username,
                email = excluded.email,
                avatar_url = excluded.avatar_url
            ",
        )
        .bind(self.user_id.as_str())
        .bind(self.active)
        .bind(self.session.as_str())
        .bind(expires)
        .bind(self.refresh_token.as_deref())
        .bind(self.username.as_deref())
        .bind(self.email.as_deref())
        .bind(self.avatar_url.as_deref())
        .execute(exec)
        .await?;

        Ok(())
    }

    pub async fn deactivate_all(
        exec: impl sqlx::Executor<'_, Database = sqlx::Sqlite>,
    ) -> crate::Result<()> {
        sqlx::query!(
            "
                UPDATE modrinth_users
                SET active = FALSE
                "
        )
        .execute(exec)
        .await?;

        Ok(())
    }

    pub async fn remove(
        user_id: &str,
        exec: impl sqlx::Executor<'_, Database = sqlx::Sqlite>,
    ) -> crate::Result<()> {
        sqlx::query!(
            "
            DELETE FROM modrinth_users WHERE id = $1
            ",
            user_id,
        )
        .execute(exec)
        .await?;

        Ok(())
    }

    pub(crate) async fn refresh_all(
        pool: &SqlitePool,
        fetch_semaphore: &FetchSemaphore,
    ) -> crate::Result<()> {
        let all = Self::get_all(pool).await?;

        let user_ids = all
            .into_iter()
            .filter(|credentials| !credentials.is_supabase_jwt())
            .map(|x| x.user_id)
            .collect::<Vec<_>>();
        if user_ids.is_empty() {
            return Ok(());
        }

        CachedEntry::get_user_many(
            &user_ids.iter().map(|x| &**x).collect::<Vec<_>>(),
            Some(CacheBehaviour::Bypass),
            pool,
            fetch_semaphore,
        )
        .await?;

        Ok(())
    }
}

pub fn is_supabase_jwt(token: &str) -> bool {
    token.starts_with(SUPABASE_JWT_PREFIX)
}

pub const fn get_login_url() -> &'static str {
    "https://kumo-omega.vercel.app/auth/sign-in"
}

pub const fn get_signup_url() -> &'static str {
    "https://kumo-omega.vercel.app/auth/sign-up"
}

pub async fn finish_login_flow(
    code: &str,
    refresh_token: Option<&str>,
    semaphore: &FetchSemaphore,
    exec: impl sqlx::Executor<'_, Database = sqlx::Sqlite>,
) -> crate::Result<ModrinthCredentials> {
    // The authorization code actually is the access token, since labrinth doesn't
    // issue separate authorization codes. Therefore, this is equivalent to an
    // implicit OAuth grant flow, and no additional exchanging or finalization is
    // needed. TODO not do this for the reasons outlined at
    // https://oauth.net/2/grant-types/implicit/

    if is_supabase_jwt(code) {
        let profile = parse_supabase_jwt(code)?;

        return Ok(ModrinthCredentials {
            session: code.to_string(),
            refresh_token: refresh_token.map(str::to_string),
            expires: profile.expires,
            user_id: profile.user_id,
            username: Some(profile.username),
            email: profile.email,
            avatar_url: profile.avatar_url,
            active: true,
        });
    }

    let info = fetch_info(code, semaphore, exec).await?;

    Ok(ModrinthCredentials {
        session: code.to_string(),
        refresh_token: refresh_token.map(str::to_string),
        expires: Utc::now() + Duration::weeks(2),
        user_id: info.id,
        username: Some(info.username),
        email: None,
        avatar_url: info.avatar_url,
        active: true,
    })
}

struct SupabaseJwtProfile {
    user_id: String,
    username: String,
    email: Option<String>,
    avatar_url: Option<String>,
    expires: DateTime<Utc>,
}

#[derive(Deserialize)]
struct SupabaseJwtClaims {
    #[serde(default)]
    sub: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    exp: Option<i64>,
    #[serde(default)]
    user_metadata: serde_json::Value,
}

fn parse_supabase_jwt(token: &str) -> crate::Result<SupabaseJwtProfile> {
    let payload = token
        .split('.')
        .nth(1)
        .ok_or_else(|| anyhow!("invalid Supabase JWT: missing payload"))?;
    let decoded = BASE64_URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| anyhow!("invalid Supabase JWT: payload is not base64url"))?;
    let claims: SupabaseJwtClaims = serde_json::from_slice(&decoded)
        .map_err(|error| anyhow!("invalid Supabase JWT payload: {error}"))?;

    let user_id = claims
        .sub
        .map(|sub| sub.trim().to_string())
        .filter(|sub| !sub.is_empty())
        .ok_or_else(|| anyhow!("invalid Supabase JWT: missing sub claim"))?;
    let email = claims
        .email
        .map(|email| email.trim().to_string())
        .filter(|email| !email.is_empty());
    let username = metadata_string(
        &claims.user_metadata,
        &["nickname", "minecraft_name", "user_name", "name", "full_name"],
    )
    .or_else(|| {
        email
            .as_deref()
            .and_then(|email| email.split('@').next())
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
    })
    .unwrap_or_else(|| "player".to_string());
    let avatar_url = metadata_string(&claims.user_metadata, &["avatar_url", "picture"]);
    let expires = claims
        .exp
        .and_then(|exp| Utc.timestamp_opt(exp, 0).single())
        .unwrap_or_else(|| Utc::now() + Duration::weeks(2));

    Ok(SupabaseJwtProfile {
        user_id,
        username,
        email,
        avatar_url,
        expires,
    })
}

fn metadata_string(metadata: &serde_json::Value, keys: &[&str]) -> Option<String> {
    let object = metadata.as_object()?;
    keys.iter().find_map(|key| {
        object
            .get(*key)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

async fn fetch_info(
    token: &str,
    semaphore: &FetchSemaphore,
    exec: impl sqlx::Executor<'_, Database = sqlx::Sqlite>,
) -> crate::Result<crate::state::cache::User> {
    let result = fetch_advanced(
        Method::GET,
        concat!(env!("MODRINTH_API_URL"), "user"),
        None,
        None,
        Some(("Authorization", token)),
        None,
        None,
        Some("/v2/user"),
        semaphore,
        exec,
    )
    .await?;
    let value = serde_json::from_slice(&result)?;

    Ok(value)
}
