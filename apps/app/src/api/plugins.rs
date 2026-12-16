use crate::api::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};

pub fn init<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("kumo-plugins")
        .invoke_handler(tauri::generate_handler![
            plugin_install,
            plugin_list,
            plugin_get,
            plugin_set_enabled,
            plugin_uninstall,
            plugin_host_html,
            plugin_storage_get,
            plugin_storage_set,
        ])
        .build()
}

const PLUGINS_DIR_NAME: &str = "plugins";
const APP_DATA_DIR_NAME: &str = "Kumo app";
const INDEX_FILE_NAME: &str = "index.json";
const STORAGE_FILE_NAME: &str = "storage.json";
const HOST_HTML_FILE_NAME: &str = "_host.html";
const MANIFEST_FILE_NAME: &str = "manifest.json";
const DEFAULT_ENTRYPOINT: &str = "main.js";
const DEFAULT_ICON_FILE: &str = "logo.png";
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_CODE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_STYLE_BYTES: u64 = 512 * 1024;
const MAX_ICON_BYTES: u64 = 1024 * 1024;
const PLUGIN_ICON_DIMENSION: u32 = 64;

/// Permissions a plugin may declare in its manifest. Unknown permissions are
/// dropped during install so plugins cannot claim capabilities the host does
/// not implement.
pub const KNOWN_PERMISSIONS: &[&str] =
    &["ui", "notifications", "storage", "launcher.info"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    id: String,
    name: String,
    version: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    entrypoint: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    permissions: Vec<String>,
}

impl PluginManifest {
    fn entrypoint(&self) -> &str {
        if self.entrypoint.is_empty() {
            DEFAULT_ENTRYPOINT
        } else {
            &self.entrypoint
        }
    }

    fn icon_file(&self) -> &str {
        if self.icon.is_empty() {
            DEFAULT_ICON_FILE
        } else {
            &self.icon
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PluginStateEntry {
    enabled: bool,
    permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PluginsIndex {
    #[serde(default)]
    plugins: HashMap<String, PluginStateEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginInfo {
    id: String,
    name: String,
    version: String,
    author: String,
    description: String,
    enabled: bool,
    permissions: Vec<String>,
    entrypoint: String,
    icon_file: String,
    has_icon: bool,
    has_style: bool,
    dir: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginDetail {
    #[serde(flatten)]
    info: PluginInfo,
    manifest: PluginManifest,
}

fn plugins_root() -> Option<PathBuf> {
    dirs::data_dir()
        .map(|data_dir| data_dir.join(APP_DATA_DIR_NAME).join(PLUGINS_DIR_NAME))
}

pub fn plugins_dir() -> Option<PathBuf> {
    plugins_root()
}

fn index_path() -> Option<PathBuf> {
    plugins_root().map(|root| root.join(INDEX_FILE_NAME))
}

fn read_index() -> PluginsIndex {
    let Some(path) = index_path() else {
        return PluginsIndex::default();
    };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|contents| serde_json::from_str(&contents).ok())
        .unwrap_or_default()
}

fn write_index(index: &PluginsIndex) -> Result<()> {
    let Some(path) = index_path() else {
        return Err(anyhow::anyhow!("Cannot resolve plugins directory").into());
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let contents = serde_json::to_string_pretty(index)?;
    std::fs::write(path, contents)?;
    Ok(())
}

fn plugin_dir(id: &str) -> Result<PathBuf> {
    validate_plugin_id(id)?;
    let Some(root) = plugins_root() else {
        return Err(anyhow::anyhow!("Cannot resolve plugins directory").into());
    };
    Ok(root.join(id))
}

fn validate_plugin_id(id: &str) -> Result<()> {
    let valid = !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| {
            c.is_ascii_lowercase()
                || c.is_ascii_digit()
                || matches!(c, '.' | '_' | '-')
        })
        && id
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    if !valid {
        return Err(anyhow::anyhow!(
            "Invalid plugin id '{id}': use lowercase letters, digits, '.', '_' or '-'"
        )
        .into());
    }
    Ok(())
}

fn read_manifest(dir: &Path) -> Result<PluginManifest> {
    let path = dir.join(MANIFEST_FILE_NAME);
    let contents = std::fs::read_to_string(&path)
        .map_err(|_| anyhow::anyhow!("Plugin is missing manifest.json"))?;
    let manifest: PluginManifest = serde_json::from_str(&contents)
        .map_err(|error| anyhow::anyhow!("Invalid manifest.json: {error}"))?;

    if manifest.id.is_empty()
        || manifest.name.is_empty()
        || manifest.version.is_empty()
    {
        return Err(anyhow::anyhow!(
            "manifest.json requires non-empty 'id', 'name' and 'version'"
        )
        .into());
    }
    validate_plugin_id(&manifest.id)?;
    if manifest.version.len() > 64 {
        return Err(
            anyhow::anyhow!("manifest.json 'version' is too long").into()
        );
    }
    Ok(manifest)
}

fn safe_root_file_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.starts_with('.')
        && name.len() <= 128
}

#[derive(Debug)]
struct PluginPackage {
    manifest: PluginManifest,
    files: HashMap<String, Vec<u8>>,
}

fn read_zip_entry<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
    max_bytes: u64,
) -> Result<Option<Vec<u8>>> {
    let Ok(mut file) = archive.by_name(name) else {
        return Ok(None);
    };
    if file.size() > max_bytes {
        return Err(anyhow::anyhow!(
            "Plugin file '{name}' is too large ({} bytes)",
            file.size()
        )
        .into());
    }
    let mut bytes = Vec::with_capacity(file.size() as usize);
    file.read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

fn validate_png_icon(bytes: &[u8]) -> Result<()> {
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(anyhow::anyhow!("logo.png is not a valid PNG file").into());
    }
    let reader = std::io::Cursor::new(bytes);
    let dimensions =
        image::ImageReader::with_format(reader, image::ImageFormat::Png)
            .into_dimensions()
            .map_err(|_| anyhow::anyhow!("logo.png is not a valid PNG file"))?;
    if dimensions != (PLUGIN_ICON_DIMENSION, PLUGIN_ICON_DIMENSION) {
        return Err(anyhow::anyhow!(
            "logo.png must be exactly {PLUGIN_ICON_DIMENSION}x{PLUGIN_ICON_DIMENSION} pixels, got {}x{}",
            dimensions.0,
            dimensions.1
        )
        .into());
    }
    Ok(())
}

fn parse_plugin_package(bytes: &[u8]) -> Result<PluginPackage> {
    let cursor = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor).map_err(|error| {
        anyhow::anyhow!("File is not a valid .plugin archive: {error}")
    })?;

    let manifest_bytes =
        read_zip_entry(&mut archive, MANIFEST_FILE_NAME, MAX_MANIFEST_BYTES)?
            .ok_or_else(|| {
            anyhow::anyhow!("Plugin archive is missing manifest.json")
        })?;

    let manifest_text = String::from_utf8(manifest_bytes)
        .map_err(|_| anyhow::anyhow!("manifest.json is not valid UTF-8"))?;
    let manifest: PluginManifest = serde_json::from_str(&manifest_text)
        .map_err(|error| anyhow::anyhow!("Invalid manifest.json: {error}"))?;

    if manifest.id.is_empty()
        || manifest.name.is_empty()
        || manifest.version.is_empty()
    {
        return Err(anyhow::anyhow!(
            "manifest.json requires non-empty 'id', 'name' and 'version'"
        )
        .into());
    }
    validate_plugin_id(&manifest.id)?;
    if manifest.version.len() > 64 {
        return Err(
            anyhow::anyhow!("manifest.json 'version' is too long").into()
        );
    }
    if manifest.name.len() > 128 || manifest.description.len() > 2048 {
        return Err(anyhow::anyhow!(
            "manifest.json 'name' or 'description' is too long"
        )
        .into());
    }

    let entrypoint = manifest.entrypoint().to_string();
    if !safe_root_file_name(&entrypoint) || !entrypoint.ends_with(".js") {
        return Err(anyhow::anyhow!(
            "manifest.json 'entrypoint' must be a .js file at the archive root"
        )
        .into());
    }

    let mut files = HashMap::new();

    let code = read_zip_entry(&mut archive, &entrypoint, MAX_CODE_BYTES)?
        .ok_or_else(|| {
            anyhow::anyhow!(
                "Plugin archive is missing entrypoint '{entrypoint}'"
            )
        })?;
    files.insert(entrypoint.clone(), code);

    if let Some(style) =
        read_zip_entry(&mut archive, "style.css", MAX_STYLE_BYTES)?
    {
        files.insert("style.css".to_string(), style);
    }

    let icon_name = manifest.icon_file().to_string();
    if !safe_root_file_name(&icon_name) {
        return Err(anyhow::anyhow!(
            "manifest.json 'icon' must be a file name at the archive root"
        )
        .into());
    }
    if icon_name == "manifest.json"
        || icon_name == "style.css"
        || icon_name == entrypoint
    {
        return Err(anyhow::anyhow!(
            "manifest.json 'icon' conflicts with a reserved plugin file"
        )
        .into());
    }
    let icon =
        read_zip_entry(&mut archive, &icon_name, MAX_ICON_BYTES)?
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "Plugin archive is missing icon '{icon_name}' (a {PLUGIN_ICON_DIMENSION}x{PLUGIN_ICON_DIMENSION} PNG is required)"
                )
            })?;
    validate_png_icon(&icon)?;
    files.insert(icon_name, icon);

    Ok(PluginPackage { manifest, files })
}

fn collect_plugin_infos() -> Result<Vec<PluginInfo>> {
    let index = read_index();
    let mut infos = Vec::new();

    for (id, state) in &index.plugins {
        let dir = plugin_dir(id)?;
        let manifest = match read_manifest(&dir) {
            Ok(manifest) => manifest,
            Err(error) => {
                tracing::warn!("Skipping plugin '{id}': {error:?}");
                continue;
            }
        };
        infos.push(PluginInfo {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            author: manifest.author.clone(),
            description: manifest.description.clone(),
            enabled: state.enabled,
            permissions: state.permissions.clone(),
            entrypoint: manifest.entrypoint().to_string(),
            icon_file: manifest.icon_file().to_string(),
            has_icon: dir.join(manifest.icon_file()).is_file(),
            has_style: dir.join("style.css").is_file(),
            dir: dir.to_string_lossy().to_string(),
        });
    }

    infos.sort_by_key(|info| info.name.to_lowercase());
    Ok(infos)
}

pub fn is_plugin_file_arg(arg: &str) -> bool {
    Path::new(arg)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("plugin"))
}

fn install_plugin_file(path: &str) -> Result<PluginInfo> {
    {
        let source = PathBuf::from(path);
        if !source
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("plugin"))
        {
            return Err(anyhow::anyhow!(
                "Only .plugin files can be installed"
            )
            .into());
        }
        let bytes = std::fs::read(&source).map_err(|error| {
            anyhow::anyhow!("Cannot read '{path}': {error}")
        })?;
        if bytes.len() > 16 * 1024 * 1024 {
            return Err(anyhow::anyhow!("Plugin archive is too large").into());
        }

        let package = parse_plugin_package(&bytes)?;
        let id = package.manifest.id.clone();
        let dir = plugin_dir(&id)?;

        let mut index = read_index();
        if index.plugins.contains_key(&id) || dir.exists() {
            return Err(
                anyhow::anyhow!("Plugin '{id}' is already installed").into()
            );
        }

        let staging = dir.with_extension("installing");
        if staging.exists() {
            std::fs::remove_dir_all(&staging)?;
        }
        std::fs::create_dir_all(&staging)?;

        let write_result = (|| -> Result<()> {
            std::fs::write(
                staging.join(MANIFEST_FILE_NAME),
                serde_json::to_vec_pretty(&package.manifest)?,
            )?;
            for (name, contents) in &package.files {
                std::fs::write(staging.join(name), contents)?;
            }
            Ok(())
        })();

        if let Err(error) = write_result {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(error);
        }

        std::fs::rename(&staging, &dir).map_err(|error| {
            let _ = std::fs::remove_dir_all(&staging);
            anyhow::anyhow!("Cannot move plugin into place: {error}")
        })?;

        let permissions: Vec<String> = package
            .manifest
            .permissions
            .iter()
            .filter(|permission| {
                KNOWN_PERMISSIONS.contains(&permission.as_str())
            })
            .cloned()
            .collect();
        if permissions.len() != package.manifest.permissions.len() {
            tracing::warn!(
                "Plugin '{}' declared unknown permissions; they were ignored",
                package.manifest.id
            );
        }

        index.plugins.insert(
            id.clone(),
            PluginStateEntry {
                enabled: true,
                permissions,
            },
        );
        write_index(&index)?;

        let info = PluginInfo {
            id: package.manifest.id.clone(),
            name: package.manifest.name.clone(),
            version: package.manifest.version.clone(),
            author: package.manifest.author.clone(),
            description: package.manifest.description.clone(),
            enabled: true,
            permissions: index.plugins[&id].permissions.clone(),
            entrypoint: package.manifest.entrypoint().to_string(),
            icon_file: package.manifest.icon_file().to_string(),
            has_icon: package.files.contains_key(package.manifest.icon_file()),
            has_style: package.files.contains_key("style.css"),
            dir: dir.to_string_lossy().to_string(),
        };
        Ok(info)
    }
}

#[tauri::command]
pub async fn plugin_install(path: String) -> Result<PluginInfo> {
    tauri::async_runtime::spawn_blocking(move || install_plugin_file(&path))
        .await?
}

/// Installs a `.plugin` file passed on the command line (file association
/// or drag & drop onto the executable) and notifies the frontend.
pub async fn handle_plugin_file(app: tauri::AppHandle, path: String) {
    use tauri::{Emitter, Manager};

    let install_path = path.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        install_plugin_file(&install_path)
    })
    .await;

    match result {
        Ok(Ok(info)) => {
            tracing::info!(
                "Installed plugin '{}' ({}) from file association",
                info.name,
                info.id
            );
            let _ = app.emit("plugin-installed", &info);
        }
        Ok(Err(error)) => {
            tracing::warn!("Failed to install plugin file '{path}': {error:?}");
            let _ = app.emit(
                "plugin-install-failed",
                serde_json::json!({
                    "path": path,
                    "message": format!("{error:?}"),
                }),
            );
        }
        Err(error) => {
            tracing::warn!("Plugin install task failed: {error}");
        }
    }

    if let Some(window) = app.get_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
pub async fn plugin_list() -> Result<Vec<PluginInfo>> {
    tauri::async_runtime::spawn_blocking(collect_plugin_infos).await?
}

#[tauri::command]
pub async fn plugin_get(id: String) -> Result<PluginDetail> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = plugin_dir(&id)?;
        let manifest = read_manifest(&dir)?;
        let index = read_index();
        let state = index.plugins.get(&id).cloned().unwrap_or_default();
        Ok(PluginDetail {
            info: PluginInfo {
                id: manifest.id.clone(),
                name: manifest.name.clone(),
                version: manifest.version.clone(),
                author: manifest.author.clone(),
                description: manifest.description.clone(),
                enabled: state.enabled,
                permissions: state.permissions,
                entrypoint: manifest.entrypoint().to_string(),
                icon_file: manifest.icon_file().to_string(),
                has_icon: dir.join(manifest.icon_file()).is_file(),
                has_style: dir.join("style.css").is_file(),
                dir: dir.to_string_lossy().to_string(),
            },
            manifest,
        })
    })
    .await?
}

#[tauri::command]
pub async fn plugin_set_enabled(id: String, enabled: bool) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut index = read_index();
        let entry = index
            .plugins
            .get_mut(&id)
            .ok_or_else(|| anyhow::anyhow!("Plugin '{id}' is not installed"))?;
        entry.enabled = enabled;
        write_index(&index)
    })
    .await?
}

#[tauri::command]
pub async fn plugin_uninstall(id: String) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = plugin_dir(&id)?;
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        let mut index = read_index();
        index.plugins.remove(&id);
        write_index(&index)
    })
    .await?
}

const HOST_HTML_TEMPLATE: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src data:; connect-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'">
<style>
html, body { margin: 0; padding: 0; background: transparent; color: #e4e4e7; font-family: system-ui, sans-serif; }
</style>
__STYLE_LINK__
</head>
<body>
<script>
(function () {
	'use strict';
	var pending = new Map();
	var listeners = new Map();
	var seq = 0;
	var readyResolvers = [];
	var initPayload = null;

	function post(message) {
		parent.postMessage(Object.assign({ __kumoPlugin: 1 }, message), '*');
	}

	function invoke(method, args) {
		return new Promise(function (resolve, reject) {
			var id = 'req-' + (++seq);
			pending.set(id, { resolve: resolve, reject: reject });
			post({ kind: 'request', id: id, method: method, args: args || [] });
		});
	}

	var api = {
		manifest: null,
		surface: null,
		invoke: invoke,
		on: function (event, callback) {
			if (!listeners.has(event)) listeners.set(event, []);
			listeners.get(event).push(callback);
			return function () {
				var list = listeners.get(event) || [];
				var index = list.indexOf(callback);
				if (index >= 0) list.splice(index, 1);
			};
		},
		whenReady: function () {
			if (initPayload) return Promise.resolve(initPayload);
			return new Promise(function (resolve) { readyResolvers.push(resolve); });
		}
	};

	api.ui = {
		registerTab: function (definition) { return invoke('ui.registerTab', [definition]); },
		registerWidget: function (definition) { return invoke('ui.registerWidget', [definition]); },
		registerButton: function (definition) { return invoke('ui.registerButton', [definition]); },
		notify: function (notification) { return invoke('ui.notify', [notification]); },
		setAccentColor: function (color) { return invoke('ui.setAccentColor', [color]); }
	};
	api.launcher = {
		getInfo: function () { return invoke('launcher.getInfo', []); }
	};
	api.storage = {
		get: function (key) { return invoke('storage.get', [key]); },
		set: function (key, value) { return invoke('storage.set', [key, value]); }
	};
	api.log = function () {
		var args = Array.prototype.slice.call(arguments);
		post({ kind: 'log', args: args.map(String) });
	};

	window.KumoPluginAPI = api;

	window.addEventListener('message', function (event) {
		var data = event.data;
		if (!data || data.__kumoPlugin !== 1) return;
		if (data.kind === 'response') {
			var entry = pending.get(data.id);
			if (!entry) return;
			pending.delete(data.id);
			if (data.error) entry.reject(new Error(data.error));
			else entry.resolve(data.result);
		} else if (data.kind === 'event' && data.event === 'init') {
			initPayload = data.payload || {};
			api.manifest = initPayload.manifest || null;
			api.surface = initPayload.surface || null;
			readyResolvers.splice(0).forEach(function (resolve) { resolve(initPayload); });
			(listeners.get('init') || []).forEach(function (cb) { cb(initPayload); });
		}
	});
})();
</script>
__ENTRYPOINT__
</body>
</html>
"#;

fn render_host_html(manifest: &PluginManifest, has_style: bool) -> String {
    let style_link = if has_style {
        "<link rel=\"stylesheet\" href=\"style.css\">"
    } else {
        ""
    };
    let entrypoint =
        format!("<script src=\"{}\"></script>", manifest.entrypoint());
    HOST_HTML_TEMPLATE
        .replace("__STYLE_LINK__", style_link)
        .replace("__ENTRYPOINT__", &entrypoint)
}

/// Ensures the sandbox host document exists inside the plugin directory and
/// returns its absolute path so the frontend can load it through the asset
/// protocol.
#[tauri::command]
pub async fn plugin_host_html(id: String) -> Result<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = plugin_dir(&id)?;
        let manifest = read_manifest(&dir)?;
        let has_style = dir.join("style.css").is_file();
        let contents = render_host_html(&manifest, has_style);
        let path = dir.join(HOST_HTML_FILE_NAME);
        std::fs::write(&path, contents)?;
        Ok(path.to_string_lossy().to_string())
    })
    .await?
}

fn storage_path(id: &str) -> Result<PathBuf> {
    Ok(plugin_dir(id)?.join(STORAGE_FILE_NAME))
}

fn ensure_storage_permission(id: &str) -> Result<()> {
    let index = read_index();
    let granted = index
        .plugins
        .get(id)
        .map(|entry| entry.permissions.iter().any(|p| p == "storage"))
        .unwrap_or(false);
    if !granted {
        return Err(anyhow::anyhow!(
            "Plugin '{id}' does not have the 'storage' permission"
        )
        .into());
    }
    Ok(())
}

fn read_storage(id: &str) -> Result<Map<String, Value>> {
    let path = storage_path(id)?;
    let contents = match std::fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Map::new());
        }
        Err(error) => return Err(error.into()),
    };
    let value: Value = serde_json::from_str(&contents)
        .map_err(|error| anyhow::anyhow!("Corrupt plugin storage: {error}"))?;
    Ok(value.as_object().cloned().unwrap_or_default())
}

#[tauri::command]
pub async fn plugin_storage_get(id: String, key: String) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        ensure_storage_permission(&id)?;
        let storage = read_storage(&id)?;
        Ok(storage.get(&key).cloned().unwrap_or(Value::Null))
    })
    .await?
}

#[tauri::command]
pub async fn plugin_storage_set(
    id: String,
    key: String,
    value: Value,
) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        ensure_storage_permission(&id)?;
        if key.len() > 256 {
            return Err(anyhow::anyhow!("Storage key is too long").into());
        }
        let mut storage = read_storage(&id)?;
        if value.is_null() {
            storage.remove(&key);
        } else {
            storage.insert(key, value);
        }
        let dir = plugin_dir(&id)?;
        std::fs::create_dir_all(&dir)?;
        let contents = serde_json::to_string_pretty(&Value::Object(storage))?;
        std::fs::write(storage_path(&id)?, contents)?;
        Ok(())
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        // Minimal valid PNG: signature + IHDR + empty IDAT + IEND is enough
        // for header-based dimension checks via the image crate? The image
        // crate requires a decodable image, so build a real 1x1-style PNG
        // with zlib-free stored scanlines is complex; instead use the `image`
        // crate to encode a solid image.
        let image = image::RgbaImage::from_pixel(
            width,
            height,
            image::Rgba([255, 0, 0, 255]),
        );
        let mut buffer = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut buffer, image::ImageFormat::Png)
            .unwrap();
        buffer.into_inner()
    }

    fn build_plugin_zip(manifest: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        for (name, contents) in files {
            writer.start_file(*name, options).unwrap();
            writer.write_all(contents).unwrap();
        }
        writer.start_file("manifest.json", options).unwrap();
        writer.write_all(manifest.as_bytes()).unwrap();
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn parses_valid_plugin() {
        let icon = png_bytes(64, 64);
        let manifest = r#"{
            "id": "hello-world",
            "name": "Hello World",
            "version": "1.0.0",
            "author": "Kumo",
            "description": "Test plugin",
            "permissions": ["ui", "storage"]
        }"#;
        let archive = build_plugin_zip(
            manifest,
            &[
                ("main.js", b"console.log('hi')".as_slice()),
                ("style.css", b"body{}".as_slice()),
                ("logo.png", icon.as_slice()),
            ],
        );
        let package = parse_plugin_package(&archive).unwrap();
        assert_eq!(package.manifest.id, "hello-world");
        assert!(package.files.contains_key("main.js"));
        assert!(package.files.contains_key("style.css"));
        assert!(package.files.contains_key("logo.png"));
    }

    #[test]
    fn rejects_wrong_icon_size() {
        let icon = png_bytes(32, 32);
        let manifest = r#"{"id":"bad-icon","name":"Bad","version":"1.0.0"}"#;
        let archive = build_plugin_zip(
            manifest,
            &[("main.js", b"x".as_slice()), ("logo.png", icon.as_slice())],
        );
        let error = parse_plugin_package(&archive).unwrap_err();
        assert!(format!("{:?}", error.0).contains("64x64"));
    }

    #[test]
    fn rejects_invalid_manifest() {
        let archive =
            build_plugin_zip("not json", &[("main.js", b"x".as_slice())]);
        assert!(parse_plugin_package(&archive).is_err());
    }

    #[test]
    fn rejects_missing_icon() {
        let manifest = r#"{"id":"no-icon","name":"No Icon","version":"1.0.0"}"#;
        let archive = build_plugin_zip(
            manifest,
            &[("main.js", b"x".as_slice()), ("style.css", b"y".as_slice())],
        );
        let error = parse_plugin_package(&archive).unwrap_err();
        assert!(format!("{:?}", error.0).contains("missing icon"));
    }

    #[test]
    fn rejects_bad_plugin_id() {
        let manifest = r#"{"id":"BAD ID!","name":"Bad","version":"1.0.0"}"#;
        let archive =
            build_plugin_zip(manifest, &[("main.js", b"x".as_slice())]);
        assert!(parse_plugin_package(&archive).is_err());
    }
}
