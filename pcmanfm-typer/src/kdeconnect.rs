use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use gio::prelude::*;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Signature, Value};

use crate::error::{Result, TypeRError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceBackend {
    KdeConnect,
    Valent,
}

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
    pub backend: DeviceBackend,
    pub object_path: String,
}

const KDE_SERVICE: &str = "org.kde.kdeconnect";
const KDE_ROOT_PATH: &str = "/modules/kdeconnect";

const VALENT_SERVICE: &str = "ca.andyholmes.Valent";
const VALENT_ROOT_PATH: &str = "/ca/andyholmes/Valent";

/// Runs blocking D-Bus/GVfs work on a background thread and invokes `on_done` on
/// the GTK main loop so the UI never freezes.
pub fn run_async<T, F, C>(work: F, on_done: C)
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    C: FnOnce(T) + 'static,
{
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(work());
    });
    let mut cb_slot = Some(on_done);
    glib::timeout_add_local(Duration::from_millis(45), move || {
        match rx.try_recv() {
            Ok(val) => {
                if let Some(cb) = cb_slot.take() {
                    cb(val);
                }
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
        }
    });
}

pub fn list_devices_async<C: FnOnce(Vec<KdeDevice>) + 'static>(on_done: C) {
    run_async(list_devices, on_done);
}

pub fn mount_sftp_async<C: FnOnce(Result<PathBuf>) + 'static>(dev: KdeDevice, on_done: C) {
    run_async(move || mount_sftp(&dev), on_done);
}

pub fn unmount_sftp_async<C: FnOnce(Result<()>) + 'static>(dev: KdeDevice, on_done: C) {
    run_async(move || unmount_sftp(&dev), on_done);
}

pub fn ping_device_async<C: FnOnce(Result<()>) + 'static>(dev: KdeDevice, on_done: C) {
    run_async(move || ping_device(&dev), on_done);
}

pub fn ring_device_async<C: FnOnce(Result<()>) + 'static>(dev: KdeDevice, on_done: C) {
    run_async(move || ring_device(&dev), on_done);
}

pub fn share_file_async<C: FnOnce(Result<()>) + 'static>(
    dev: KdeDevice,
    path: PathBuf,
    on_done: C,
) {
    run_async(move || share_file(&dev, &path), on_done);
}

pub fn share_files_async<C: FnOnce(Result<()>) + 'static>(
    dev: KdeDevice,
    paths: Vec<PathBuf>,
    on_done: C,
) {
    run_async(move || share_files(&dev, &paths), on_done);
}

/// Queries paired/connected devices from Valent (`ca.andyholmes.Valent`) and
/// KDE Connect (`org.kde.kdeconnect`), falling back to `kdeconnect-cli`.
pub fn list_devices() -> Vec<KdeDevice> {
    let mut devices = Vec::new();

    if let Ok(valent_devs) = list_valent_devices_dbus() {
        devices.extend(valent_devs);
    }

    if let Ok(kde_devs) = list_kde_devices_dbus() {
        for d in kde_devs {
            if !devices.iter().any(|existing| existing.id == d.id) {
                devices.push(d);
            }
        }
    } else if devices.is_empty() {
        if let Ok(cli_devs) = list_devices_cli() {
            devices.extend(cli_devs);
        }
    }

    devices
}

/// Queries `ca.andyholmes.Valent` via `org.freedesktop.DBus.ObjectManager.GetManagedObjects`
/// at `/ca/andyholmes/Valent` and maps active GVfs SFTP mounts.
fn list_valent_devices_dbus() -> Result<Vec<KdeDevice>> {
    let conn = Connection::session().map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
    let reply = conn
        .call_method(
            Some(VALENT_SERVICE),
            VALENT_ROOT_PATH,
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;

    let managed: HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>> = reply
        .body()
        .deserialize()
        .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;

    let gvfs_mounts = find_valent_sftp_mounts();
    let mut devices = Vec::new();

    for (obj_path, ifaces) in managed {
        let Some(props) = ifaces.get("ca.andyholmes.Valent.Device") else {
            continue;
        };

        let obj_str = obj_path.as_str().to_string();
        let id = props
            .get("Id")
            .and_then(val_as_string)
            .unwrap_or_else(|| {
                obj_str
                    .rsplit('/')
                    .next()
                    .unwrap_or(&obj_str)
                    .to_string()
            });
        let name = props
            .get("Name")
            .and_then(val_as_string)
            .unwrap_or_else(|| id.clone());
        let icon_name = props
            .get("IconName")
            .and_then(val_as_string)
            .unwrap_or_default()
            .to_lowercase();
        let state = props.get("State").and_then(val_as_u32).unwrap_or(0);

        // ValentDeviceState bitflags: 1 = CONNECTED, 2 = PAIRED
        let reachable = (state & 1) != 0;
        let paired = (state & 2) != 0;
        if !paired && !reachable {
            continue;
        }

        let device_type = if icon_name.contains("tablet") {
            "tablet"
        } else if icon_name.contains("computer") || icon_name.contains("laptop") {
            "laptop"
        } else {
            "phone"
        }
        .to_string();

        let (battery, charging) = read_valent_battery(&conn, &obj_str);
        let mount_point = match_gvfs_mount(&gvfs_mounts, &name, &id);

        devices.push(KdeDevice {
            id,
            name,
            device_type,
            reachable,
            paired,
            battery,
            charging,
            mount_point,
            backend: DeviceBackend::Valent,
            object_path: obj_str,
        });
    }

    devices.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(devices)
}

fn read_valent_battery(conn: &Connection, obj_path: &str) -> (Option<i32>, bool) {
    let Ok(reply) = conn.call_method(
        Some(VALENT_SERVICE),
        obj_path,
        Some("org.gtk.Actions"),
        "Describe",
        &("battery.state",),
    ) else {
        return (None, false);
    };

    let Ok((_, _, states)) = reply
        .body()
        .deserialize::<(bool, Signature, Vec<OwnedValue>)>()
    else {
        return (None, false);
    };

    let Some(first) = states.first() else {
        return (None, false);
    };

    let first_val: &Value<'_> = first;
    if let Value::Dict(dict) = first_val {
        let mut pct: Option<i32> = None;
        let mut chg = false;
        for (k, v) in dict.iter() {
            let Value::Str(key) = k else { continue };
            match key.as_str() {
                "percentage" => {
                    pct = match v {
                        Value::F64(f) => Some(f.round() as i32),
                        Value::I32(i) => Some(*i),
                        Value::U32(u) => Some(*u as i32),
                        Value::I64(i) => Some(*i as i32),
                        _ => None,
                    };
                }
                "charging" => {
                    if let Value::Bool(b) = v {
                        chg = *b;
                    }
                }
                _ => {}
            }
        }
        return (pct, chg);
    }

    (None, false)
}

fn list_valent_actions(conn: &Connection, obj_path: &str) -> Vec<String> {
    conn.call_method(
        Some(VALENT_SERVICE),
        obj_path,
        Some("org.gtk.Actions"),
        "List",
        &(),
    )
    .ok()
    .and_then(|msg| msg.body().deserialize::<Vec<String>>().ok())
    .unwrap_or_default()
}

fn is_valent_action_enabled(conn: &Connection, obj_path: &str, action: &str) -> Option<bool> {
    let msg = conn
        .call_method(
            Some(VALENT_SERVICE),
            obj_path,
            Some("org.gtk.Actions"),
            "Describe",
            &(action,),
        )
        .ok()?;
    let (enabled, _, _) = msg
        .body()
        .deserialize::<(bool, Signature, Vec<OwnedValue>)>()
        .ok()?;
    Some(enabled)
}

fn list_kde_devices_dbus() -> Result<Vec<KdeDevice>> {
    let conn = Connection::session().map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
    let reply = conn
        .call_method(
            Some(KDE_SERVICE),
            KDE_ROOT_PATH,
            Some("org.kde.kdeconnect.daemon"),
            "devices",
            &(false, true),
        )
        .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;

    let ids: Vec<String> = reply
        .body()
        .deserialize()
        .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;

    let mut devices = Vec::with_capacity(ids.len());
    for id in ids {
        let dev_path = format!("{}/devices/{}", KDE_ROOT_PATH, id);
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
        let mount_point = call_kde_mount_point(&conn, &sftp_path);

        devices.push(KdeDevice {
            id,
            name,
            device_type,
            reachable,
            paired,
            battery,
            charging,
            mount_point,
            backend: DeviceBackend::KdeConnect,
            object_path: dev_path,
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
        let object_path = format!("{}/devices/{}", KDE_ROOT_PATH, id);
        devices.push(KdeDevice {
            id,
            name: name.trim().to_string(),
            device_type: "phone".to_string(),
            reachable,
            paired,
            battery: None,
            charging: false,
            mount_point: None,
            backend: DeviceBackend::KdeConnect,
            object_path,
        });
    }
    Ok(devices)
}

pub fn ping_device(dev: &KdeDevice) -> Result<()> {
    match dev.backend {
        DeviceBackend::Valent => {
            activate_valent_action(&dev.object_path, "ping.ping", Vec::new())
        }
        DeviceBackend::KdeConnect => {
            if let Ok(conn) = Connection::session() {
                let ping_path = format!("{}/ping", dev.object_path);
                let res = conn.call_method(
                    Some(KDE_SERVICE),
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
                .args(["-d", &dev.id, "--ping-msg", "Ping from PCmanFM-TypeR"])
                .status()
                .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
            Ok(())
        }
    }
}

/// Rings a connected phone/device ("Find My Device") via Valent or KDE Connect.
pub fn ring_device(dev: &KdeDevice) -> Result<()> {
    match dev.backend {
        DeviceBackend::Valent => {
            let conn =
                Connection::session().map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
            let actions = list_valent_actions(&conn, &dev.object_path);
            let action = if actions.iter().any(|a| a == "ring.ring") {
                "ring.ring"
            } else if actions.iter().any(|a| a == "findmyphone.ring") {
                "findmyphone.ring"
            } else {
                "ring.ring"
            };
            activate_valent_action(&dev.object_path, action, Vec::new())
        }
        DeviceBackend::KdeConnect => {
            if let Ok(conn) = Connection::session() {
                let ring_path = format!("{}/findmyphone", dev.object_path);
                let res = conn.call_method(
                    Some(KDE_SERVICE),
                    ring_path.as_str(),
                    Some("org.kde.kdeconnect.device.findmyphone"),
                    "ring",
                    &(),
                );
                if res.is_ok() {
                    return Ok(());
                }
            }
            Command::new("kdeconnect-cli")
                .args(["-d", &dev.id, "--ring"])
                .status()
                .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
            Ok(())
        }
    }
}

pub fn mount_sftp(dev: &KdeDevice) -> Result<PathBuf> {
    match dev.backend {
        DeviceBackend::Valent => {
            if !dev.reachable {
                return Err(TypeRError::KdeConnect(format!(
                    "{} is offline / unreachable over Valent.",
                    dev.name
                )));
            }
            if let Some(existing) = match_gvfs_mount(&find_valent_sftp_mounts(), &dev.name, &dev.id) {
                return Ok(existing);
            }

            let conn =
                Connection::session().map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
            let actions = list_valent_actions(&conn, &dev.object_path);

            let action_to_run = if actions.iter().any(|a| a == "sftp.mount") {
                "sftp.mount"
            } else if actions.iter().any(|a| a == "sftp.browse") {
                "sftp.browse"
            } else {
                return Err(TypeRError::KdeConnect(format!(
                    "SFTP filesystem plugin is not active on {}. Enable Filesystem Expose in Valent settings for this device.",
                    dev.name
                )));
            };

            if is_valent_action_enabled(&conn, &dev.object_path, action_to_run) == Some(false) {
                return Err(TypeRError::KdeConnect(format!(
                    "Valent reports SFTP is disabled on {}. Unlock the phone, grant storage access in KDE Connect/Valent on Android, or expose a folder first.",
                    dev.name
                )));
            }

            activate_valent_action(&dev.object_path, action_to_run, Vec::new())?;

            for _ in 0..20 {
                thread::sleep(Duration::from_millis(160));
                let mounts = find_valent_sftp_mounts();
                if let Some(mp) = match_gvfs_mount(&mounts, &dev.name, &dev.id) {
                    return Ok(mp);
                }
            }
            Err(TypeRError::KdeConnect(format!(
                "Valent did not expose an SFTP mount for {} (action `{}` activated, no GVfs sftp mount appeared). Verify `gvfs-sftp` / `gvfs` is installed and phone storage is shared.",
                dev.name, action_to_run
            )))
        }
        DeviceBackend::KdeConnect => {
            let conn =
                Connection::session().map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
            let sftp_path = format!("{}/sftp", dev.object_path);
            let _ = conn.call_method(
                Some(KDE_SERVICE),
                sftp_path.as_str(),
                Some("org.kde.kdeconnect.device.sftp"),
                "mountAndWait",
                &(),
            );
            call_kde_mount_point(&conn, &sftp_path)
                .ok_or_else(|| TypeRError::KdeConnect("SFTP mount point unavailable".into()))
        }
    }
}

pub fn unmount_sftp(dev: &KdeDevice) -> Result<()> {
    match dev.backend {
        DeviceBackend::Valent => {
            let conn =
                Connection::session().map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
            let actions = list_valent_actions(&conn, &dev.object_path);
            let action = if actions.iter().any(|a| a == "sftp.unmount") {
                "sftp.unmount"
            } else {
                "sftp.mount"
            };
            activate_valent_action(&dev.object_path, action, Vec::new())
        }
        DeviceBackend::KdeConnect => {
            let conn =
                Connection::session().map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
            let sftp_path = format!("{}/sftp", dev.object_path);
            conn.call_method(
                Some(KDE_SERVICE),
                sftp_path.as_str(),
                Some("org.kde.kdeconnect.device.sftp"),
                "unmount",
                &(),
            )
            .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
            Ok(())
        }
    }
}

pub fn share_file(dev: &KdeDevice, file_path: &Path) -> Result<()> {
    share_files(dev, &[file_path.to_path_buf()])
}

pub fn share_files(dev: &KdeDevice, paths: &[PathBuf]) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let uris: Vec<String> = paths
        .iter()
        .map(|p| gio::File::for_path(p).uri().to_string())
        .collect();
    match dev.backend {
        DeviceBackend::Valent => {
            if activate_valent_action(
                &dev.object_path,
                "share.uris",
                vec![Value::from(uris.clone())],
            )
            .is_ok()
            {
                return Ok(());
            }
            for uri in uris {
                activate_valent_action(&dev.object_path, "share.uri", vec![Value::from(uri)])?;
            }
            Ok(())
        }
        DeviceBackend::KdeConnect => {
            let mut last_err: Option<TypeRError> = None;
            let mut sent = 0usize;
            if let Ok(conn) = Connection::session() {
                let share_path = format!("{}/share", dev.object_path);
                let mut dbus_ok = true;
                for uri in &uris {
                    let res = conn.call_method(
                        Some(KDE_SERVICE),
                        share_path.as_str(),
                        Some("org.kde.kdeconnect.device.share"),
                        "shareUrl",
                        &(uri.as_str(),),
                    );
                    if res.is_ok() {
                        sent += 1;
                    } else {
                        dbus_ok = false;
                        break;
                    }
                }
                if dbus_ok && sent == uris.len() {
                    return Ok(());
                }
            }
            for path in paths {
                let st = Command::new("kdeconnect-cli")
                    .args(["-d", &dev.id, "--share", &path.to_string_lossy()])
                    .status()
                    .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
                if !st.success() {
                    last_err = Some(TypeRError::KdeConnect(format!(
                        "kdeconnect-cli exited with {}",
                        st
                    )));
                }
            }
            if let Some(e) = last_err {
                Err(e)
            } else {
                Ok(())
            }
        }
    }
}

fn activate_valent_action(
    obj_path: &str,
    action_name: &str,
    params: Vec<Value<'_>>,
) -> Result<()> {
    let conn = Connection::session().map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
    let platform_data: HashMap<&str, Value<'_>> = HashMap::new();
    conn.call_method(
        Some(VALENT_SERVICE),
        obj_path,
        Some("org.gtk.Actions"),
        "Activate",
        &(action_name, params, platform_data),
    )
    .map_err(|e| TypeRError::KdeConnect(e.to_string()))?;
    Ok(())
}

/// Discovers active KDE Connect / Valent SFTP mounts (ports 1739..=1764) in GVfs.
fn find_valent_sftp_mounts() -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();

    let vm = gio::VolumeMonitor::get();
    for m in vm.mounts() {
        let root = m.root();
        let uri = root.uri();
        if uri.starts_with("sftp://") && is_kde_sftp_port(&uri) {
            if let Some(p) = root.path() {
                found.push((m.name().to_string(), p));
            }
        }
    }

    if let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        let gvfs_dir = PathBuf::from(runtime_dir).join("gvfs");
        if let Ok(entries) = std::fs::read_dir(gvfs_dir) {
            for ent in entries.flatten() {
                let fname = ent.file_name().to_string_lossy().to_string();
                if fname.starts_with("sftp:") && is_kde_sftp_port(&fname) {
                    let path = ent.path();
                    if !found.iter().any(|(_, p)| p == &path) {
                        found.push((fname, path));
                    }
                }
            }
        }
    }

    found
}

fn is_kde_sftp_port(s: &str) -> bool {
    (1739..=1764).any(|p| s.contains(&format!("port={}", p)) || s.contains(&format!(":{}", p)))
}

fn match_gvfs_mount(mounts: &[(String, PathBuf)], name: &str, id: &str) -> Option<PathBuf> {
    let low_name = name.to_lowercase();
    let low_id = id.to_lowercase();
    if let Some((_, path)) = mounts.iter().find(|(label, path)| {
        let l = label.to_lowercase();
        let p = path.to_string_lossy().to_lowercase();
        l.contains(&low_name) || p.contains(&low_name) || l.contains(&low_id) || p.contains(&low_id)
    }) {
        return Some(path.clone());
    }
    if mounts.len() == 1 {
        return Some(mounts[0].1.clone());
    }
    None
}

fn val_as_string(v: &OwnedValue) -> Option<String> {
    let val: &Value<'_> = v;
    match val {
        Value::Str(s) => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn val_as_u32(v: &OwnedValue) -> Option<u32> {
    let val: &Value<'_> = v;
    match val {
        Value::U32(u) => Some(*u),
        Value::I32(i) if *i >= 0 => Some(*i as u32),
        _ => None,
    }
}

fn get_string_prop(conn: &Connection, path: &str, iface: &str, prop: &str) -> Option<String> {
    let msg = conn
        .call_method(
            Some(KDE_SERVICE),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(iface, prop),
        )
        .ok()?;
    let val = msg.body().deserialize::<OwnedValue>().ok()?;
    String::try_from(val).ok()
}

fn get_bool_prop(conn: &Connection, path: &str, iface: &str, prop: &str) -> Option<bool> {
    let msg = conn
        .call_method(
            Some(KDE_SERVICE),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(iface, prop),
        )
        .ok()?;
    let val = msg.body().deserialize::<OwnedValue>().ok()?;
    bool::try_from(val).ok()
}

fn get_i32_prop(conn: &Connection, path: &str, iface: &str, prop: &str) -> Option<i32> {
    let msg = conn
        .call_method(
            Some(KDE_SERVICE),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(iface, prop),
        )
        .ok()?;
    let val = msg.body().deserialize::<OwnedValue>().ok()?;
    i32::try_from(val).ok()
}

fn call_kde_mount_point(conn: &Connection, sftp_path: &str) -> Option<PathBuf> {
    let msg = conn
        .call_method(
            Some(KDE_SERVICE),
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
