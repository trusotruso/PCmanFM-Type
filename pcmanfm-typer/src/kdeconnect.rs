use std::path::{Path, PathBuf};
use std::process::Command;

use zbus::blocking::Connection;

use crate::error::{Result, TypeRError};

#[derive(Debug, Clone)]
pub struct KdeDevice {
    pub id: String,
    pub name: String,
    pub device_type: String,
    pub reachable: bool,
    pub paired: bool,
    pub battery: Option<i32>,
    pub charging: bool,
    pub mount_point: Option<PathBuf>,
}

const SERVICE: &str = "org.kde.kdeconnect";
const ROOT_PATH: &str = "/modules/kdeconnect";

/// Queries paired devices over session D-Bus (`org.kde.kdeconnect`).
/// Gracefully falls back to `kdeconnect-cli` if D-Bus introspection differs.
pub fn list_devices() -> Vec<KdeDevice> {
    if let Ok(devs) = list_devices_dbus() {
        return devs;
    }
    list_devices_cli().unwrap_or_default()
}

fn list_devices_dbus() -> Result<Vec<KdeDevice>> {
    let conn = Connection::session().map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
    let reply = conn
        .call_method(
            Some(SERVICE),
            ROOT_PATH,
            Some("org.kde.kdeconnect.daemon"),
            "devices",
            &(false, true), // onlyReachable = false, onlyPaired = true
        )
        .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;

    let ids: Vec<String> = reply
        .body()
        .deserialize()
        .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;

    let mut devices = Vec::with_capacity(ids.len());
    for id in ids {
        let dev_path = format!("{}/devices/{}", ROOT_PATH, id);
        let name = get_string_prop(&conn, &dev_path, "org.kde.kdeconnect.device", "name")
            .unwrap_or_else(|| id.clone());
        let device_type =
            get_string_prop(&conn, &dev_path, "org.kde.kdeconnect.device", "type")
                .unwrap_or_else(|| "phone".to_string());
        let reachable =
            get_bool_prop(&conn, &dev_path, "org.kde.kdeconnect.device", "isReachable")
                .unwrap_or(false);
        let paired = get_bool_prop(&conn, &dev_path, "org.kde.kdeconnect.device", "isPaired")
            .unwrap_or(true);

        let bat_path = format!("{}/battery", dev_path);
        let battery = get_i32_prop(&conn, &bat_path, "org.kde.kdeconnect.device.battery", "charge");
        let charging =
            get_bool_prop(&conn, &bat_path, "org.kde.kdeconnect.device.battery", "isCharging")
                .unwrap_or(false);

        let sftp_path = format!("{}/sftp", dev_path);
        let mount_point = call_mount_point(&conn, &sftp_path);

        devices.push(KdeDevice {
            id,
            name,
            device_type,
            reachable,
            paired,
            battery,
            charging,
            mount_point,
        });
    }
    Ok(devices)
}

fn list_devices_cli() -> Result<Vec<KdeDevice>> {
    let out = Command::new("kdeconnect-cli")
        .args(["--list-devices"])
        .output()
        .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut devices = Vec::new();
    for line in stdout.lines() {
        // Format: "- Pixel 9 Pro: 1a2b3c4d (paired and reachable)"
        let trimmed = line.trim_start_matches('-').trim();
        let Some((name, rest)) = trimmed.split_once(':') else {
            continue;
        };
        let rest = rest.trim();
        let id = rest.split_whitespace().next().unwrap_or("").to_string();
        if id.is_empty() {
            continue;
        }
        let reachable = rest.contains("reachable");
        let paired = rest.contains("paired");
        devices.push(KdeDevice {
            id,
            name: name.trim().to_string(),
            device_type: "phone".to_string(),
            reachable,
            paired,
            battery: None,
            charging: false,
            mount_point: None,
        });
    }
    Ok(devices)
}

pub fn ping_device(device_id: &str) -> Result<()> {
    if let Ok(conn) = Connection::session() {
        let ping_path = format!("{}/devices/{}/ping", ROOT_PATH, device_id);
        let res = conn.call_method(
            Some(SERVICE),
            ping_path.as_str(),
            Some("org.kde.kdeconnect.device.ping"),
            "sendPing",
            &("Ping from PCmanFM-TypeR",),
        );
        if res.is_ok() {
            return Ok(());
        }
    }
    Command::new("kdeconnect-cli")
        .args(["-d", device_id, "--ping-msg", "Ping from PCmanFM-TypeR"])
        .status()
        .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
    Ok(())
}

pub fn mount_sftp(device_id: &str) -> Result<PathBuf> {
    let conn = Connection::session().map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
    let sftp_path = format!("{}/devices/{}/sftp", ROOT_PATH, device_id);
    let _ = conn.call_method(
        Some(SERVICE),
        sftp_path.as_str(),
        Some("org.kde.kdeconnect.device.sftp"),
        "mountAndWait",
        &(),
    );
    call_mount_point(&conn, &sftp_path)
        .ok_or_else(|| TypeRError::KdeConnect("SFTP mount point unavailable".into()))
}

pub fn unmount_sftp(device_id: &str) -> Result<()> {
    let conn = Connection::session().map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
    let sftp_path = format!("{}/devices/{}/sftp", ROOT_PATH, device_id);
    conn.call_method(
        Some(SERVICE),
        sftp_path.as_str(),
        Some("org.kde.kdeconnect.device.sftp"),
        "unmount",
        &(),
    )
    .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
    Ok(())
}

pub fn share_file(device_id: &str, file_path: &Path) -> Result<()> {
    let url = format!("file://{}", file_path.to_string_lossy());
    if let Ok(conn) = Connection::session() {
        let share_path = format!("{}/devices/{}/share", ROOT_PATH, device_id);
        let res = conn.call_method(
            Some(SERVICE),
            share_path.as_str(),
            Some("org.kde.kdeconnect.device.share"),
            "shareUrl",
            &(url.as_str(),),
        );
        if res.is_ok() {
            return Ok(());
        }
    }
    Command::new("kdeconnect-cli")
        .args(["-d", device_id, "--share", &file_path.to_string_lossy()])
        .status()
        .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
    Ok(())
}

fn get_string_prop(conn: &Connection, path: &str, iface: &str, prop: &str) -> Option<String> {
    let msg = conn
        .call_method(
            Some(SERVICE),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(iface, prop),
        )
        .ok()?;
    let val = msg.body().deserialize::<zbus::zvariant::OwnedValue>().ok()?;
    String::try_from(val).ok()
}

fn get_bool_prop(conn: &Connection, path: &str, iface: &str, prop: &str) -> Option<bool> {
    let msg = conn
        .call_method(
            Some(SERVICE),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(iface, prop),
        )
        .ok()?;
    let val = msg.body().deserialize::<zbus::zvariant::OwnedValue>().ok()?;
    bool::try_from(val).ok()
}

fn get_i32_prop(conn: &Connection, path: &str, iface: &str, prop: &str) -> Option<i32> {
    let msg = conn
        .call_method(
            Some(SERVICE),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(iface, prop),
        )
        .ok()?;
    let val = msg.body().deserialize::<zbus::zvariant::OwnedValue>().ok()?;
    i32::try_from(val).ok()
}

fn call_mount_point(conn: &Connection, sftp_path: &str) -> Option<PathBuf> {
    let msg = conn
        .call_method(
            Some(SERVICE),
            sftp_path,
            Some("org.kde.kdeconnect.device.sftp"),
            "mountPoint",
            &(),
        )
        .ok()?;
    let p: String = msg.body().deserialize().ok()?;
    if p.is_empty() {
        None
    } else {
        Some(PathBuf::from(p))
    }
}
