//! Cross-launcher bridge: detects other Minecraft launchers on the PC and
//! allows exporting servers/packs to them.

use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use tauri::{Runtime, command};

use quartz_nbt::{NbtCompound, NbtList, NbtTag};

use super::Result;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedLauncher {
    pub name: String,
    pub folder: String,
    pub kind: String,
}

#[command]
pub async fn cross_launcher_detect() -> Result<Vec<DetectedLauncher>> {
    let mut found = Vec::new();

    if let Some(appdata) = dirs::data_dir() {
        let checks = [
            ("Prism Launcher", "PrismLauncher", "prism"),
            ("CurseForge", ".curseforge", "curseforge"),
        ];

        for (name, folder, kind) in &checks {
            let path = appdata.join(folder);
            if path.exists() {
                found.push(DetectedLauncher {
                    name: name.to_string(),
                    folder: path.to_string_lossy().to_string(),
                    kind: kind.to_string(),
                });
            }
        }
    }

    if let Some(home) = dirs::home_dir() {
        let minecraft = home.join(".minecraft");
        if minecraft.exists() {
            found.push(DetectedLauncher {
                name: "Minecraft (vanilla)".to_string(),
                folder: minecraft.to_string_lossy().to_string(),
                kind: "vanilla".to_string(),
            });
        }
    }

    Ok(found)
}

async fn read_servers(path: &Path) -> Result<Vec<NbtCompound>> {
    let bytes = tokio::fs::read(path).await?;
    if bytes.is_empty() {
        return Ok(Vec::new());
    }

    let (root, _) = quartz_nbt::io::read_nbt(
        &mut Cursor::new(bytes),
        quartz_nbt::io::Flavor::Uncompressed,
    )
    .map_err(|error| {
        anyhow::anyhow!("Не вдалося прочитати servers.dat: {error}")
    })?;

    let list = root.get::<_, &NbtList>("servers").map_err(|_| {
        anyhow::anyhow!("servers.dat не містить списку серверів")
    })?;

    Ok(list
        .iter()
        .filter_map(|tag| match tag {
            NbtTag::Compound(compound) => Some(compound.clone()),
            _ => None,
        })
        .collect())
}

async fn write_servers(path: &Path, servers: &[NbtCompound]) -> Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let mut list = NbtList::new();
    for server in servers {
        list.push(server.clone());
    }
    let mut root = NbtCompound::new();
    root.insert("servers", list);

    let mut bytes = Vec::new();
    quartz_nbt::io::write_nbt(
        &mut bytes,
        None,
        &root,
        quartz_nbt::io::Flavor::Uncompressed,
    )
    .map_err(|error| {
        anyhow::anyhow!("Не вдалося записати servers.dat: {error}")
    })?;

    tokio::fs::write(path, bytes).await?;
    Ok(())
}

#[command]
pub async fn cross_launcher_add_server(
    launcher_kind: String,
    launcher_folder: String,
    server_name: String,
    server_address: String,
) -> Result<()> {
    let folder = PathBuf::from(&launcher_folder);
    if !folder.exists() {
        return Err(anyhow::anyhow!("Launcher folder not found").into());
    }

    let servers_dat = match launcher_kind.as_str() {
        "prism" | "modrinth" | "vanilla" => folder.join("servers.dat"),
        "curseforge" => folder.join("minecraft").join("servers.dat"),
        _ => return Err(anyhow::anyhow!("Unknown launcher kind").into()),
    };

    let mut servers = if servers_dat.exists() {
        read_servers(&servers_dat).await?
    } else {
        Vec::new()
    };

    let address = server_address.trim();
    let duplicate = servers.iter().any(|server| {
        server
            .get::<_, &str>("ip")
            .unwrap_or_default()
            .trim()
            .eq_ignore_ascii_case(address)
    });
    if duplicate {
        return Ok(());
    }

    let mut server = NbtCompound::new();
    server.insert("name", server_name.trim().to_string());
    server.insert("ip", address.to_string());
    server.insert("hidden", 0_i8);
    servers.push(server);

    write_servers(&servers_dat, &servers).await
}

pub fn init<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::<R, ()>::new("cross-launcher")
        .invoke_handler(tauri::generate_handler![
            cross_launcher_detect,
            cross_launcher_add_server,
        ])
        .build()
}
