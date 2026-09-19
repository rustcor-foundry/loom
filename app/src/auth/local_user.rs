use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use warp_core::user_preferences::GetUserPreferences as _;
use warpui::AppContext;
use warpui_extras::secure_storage::AppContextExt as _;

const LOCAL_APP_LOCK_ENABLED_KEY: &str = "LocalAppLockEnabled";
const LOCAL_APP_LOCK_SECRET_KEY: &str = "LocalAppLockSecret";

#[derive(Serialize, Deserialize)]
struct StoredLocalAppLockSecret {
    salt: String,
    hash: String,
}

pub fn is_local_app_lock_enabled(ctx: &AppContext) -> bool {
    ctx.private_user_preferences()
        .read_value(LOCAL_APP_LOCK_ENABLED_KEY)
        .unwrap_or_default()
        .and_then(|value| serde_json::from_str::<bool>(&value).ok())
        .unwrap_or(false)
}

pub fn set_local_app_lock_enabled(enabled: bool, ctx: &AppContext) {
    let _ = ctx.private_user_preferences().write_value(
        LOCAL_APP_LOCK_ENABLED_KEY,
        serde_json::to_string(&enabled).expect("bool serializes to JSON"),
    );
}

pub fn has_local_app_lock_secret(ctx: &AppContext) -> bool {
    ctx.secure_storage()
        .read_value(LOCAL_APP_LOCK_SECRET_KEY)
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
}

pub fn is_local_app_lock_required(ctx: &AppContext) -> bool {
    is_local_app_lock_enabled(ctx) && has_local_app_lock_secret(ctx)
}

pub fn set_local_app_lock_secret(passphrase: &str, ctx: &AppContext) -> Result<()> {
    let trimmed = passphrase.trim();
    if trimmed.len() < 4 {
        return Err(anyhow!("Passphrase must be at least 4 characters long."));
    }

    let salt = Uuid::new_v4().to_string();
    let secret = StoredLocalAppLockSecret {
        hash: hash_passphrase(&salt, trimmed),
        salt,
    };
    let serialized = serde_json::to_string(&secret)?;
    ctx.secure_storage()
        .write_value(LOCAL_APP_LOCK_SECRET_KEY, &serialized)?;
    Ok(())
}

pub fn clear_local_app_lock_secret(ctx: &AppContext) {
    let _ = ctx.secure_storage().remove_value(LOCAL_APP_LOCK_SECRET_KEY);
}

pub fn verify_local_app_lock_secret(passphrase: &str, ctx: &AppContext) -> bool {
    let Ok(serialized) = ctx.secure_storage().read_value(LOCAL_APP_LOCK_SECRET_KEY) else {
        return false;
    };
    let Ok(secret) = serde_json::from_str::<StoredLocalAppLockSecret>(&serialized) else {
        return false;
    };

    hash_passphrase(&secret.salt, passphrase.trim()) == secret.hash
}

fn hash_passphrase(salt: &str, passphrase: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(passphrase.as_bytes());
    hex::encode(hasher.finalize())
}
