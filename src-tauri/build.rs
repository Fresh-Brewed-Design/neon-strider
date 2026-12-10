// Tray icon variants (running, offline, and each with the update dot) derived from icons/tray.png; see
// src/tray_art.rs.
#[path = "src/tray_art.rs"]
mod tray_art;

use std::io::{BufWriter, Cursor};
use std::path::Path;

fn write_png(path: &Path, rgba: &[u8], width: u32, height: u32) {
    let file = std::fs::File::create(path).expect("create tray variant");
    let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    writer.write_image_data(rgba).expect("png data");
}

fn tray_variants() {
    println!("cargo:rerun-if-changed=icons/tray.png");
    println!("cargo:rerun-if-changed=src/tray_art.rs");
    let bytes = std::fs::read("icons/tray.png").expect("read icons/tray.png");
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().expect("tray.png header");
    let mut buf = vec![0; reader.output_buffer_size().expect("tray.png size")];
    let info = reader.next_frame(&mut buf).expect("tray.png data");
    assert!(
        info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight,
        "icons/tray.png must be 8-bit RGBA"
    );
    let rgba = &buf[..info.buffer_size()];
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    let out = Path::new(&out);

    let (w, h) = (info.width, info.height);
    let mut running = rgba.to_vec();
    tray_art::running(&mut running, w, h);
    let mut offline = rgba.to_vec();
    tray_art::offline(&mut offline);
    for (name, px) in [
        ("idle", rgba.to_vec()),
        ("running", running),
        ("offline", offline),
    ] {
        if name != "idle" {
            write_png(&out.join(format!("tray-{name}.png")), &px, w, h);
        }
        let mut dotted = px;
        tray_art::update_dot(&mut dotted, w, h);
        write_png(&out.join(format!("tray-{name}-dot.png")), &dotted, w, h);
    }

    // The macOS menu bar's template variants (tray_art::template).
    for (name, belt, opacity) in [
        ("idle", false, 1.0),
        ("running", true, 1.0),
        ("offline", false, tray_art::TEMPLATE_OFFLINE_ALPHA),
    ] {
        let mut px = rgba.to_vec();
        tray_art::template(&mut px, belt, opacity);
        write_png(&out.join(format!("tray-template-{name}.png")), &px, w, h);
        tray_art::template_dot(&mut px, w, h);
        write_png(
            &out.join(format!("tray-template-{name}-dot.png")),
            &px,
            w,
            h,
        );
    }
}

/// Every app `#[tauri::command]` (the `generate_handler!` list in `src/lib.rs`). Declaring them
/// makes each one need an `allow-<command>` permission, so a window may call only the commands
/// its capability file lists (`capabilities/default.json` for the dashboard, `hud.json` for the
/// HUD). `src/ipc/capabilities.test.ts` checks this list, the handler and both files agree.
const APP_COMMANDS: &[&str] = &[
    "scan_bluetooth_devices",
    "connect_bluetooth_device",
    "send_bluetooth_command",
    "strava_tcx_preview",
    "strava_template_preview",
    "strava_save_for_strava",
    "get_launch_at_login",
    "set_launch_at_login",
    "sync_orchestrator_config",
    "get_rust_config",
    "history_sessions",
    "history_older",
    "history_stats",
    "program_tally",
    "get_samples",
    "delete_session",
    "trim_session_plan",
    "trim_session",
    "get_db_setting",
    "set_db_setting",
    "get_snapshot",
    "dispatch",
    "set_hud_hit_region",
    "open_log_folder",
    "export_sessions_csv",
    "program_from_session",
    "desk_day_timeline",
    "week_shape",
];

/// DATA_HAVEN's build-time settings (`.env.example`, docs/cloud.md), which
/// `cloud/config.rs` reads with `option_env!`.
const CLOUD_VARS: &[&str] = &[
    "NEON_STRIDER_FIREBASE_PROJECT_ID",
    "NEON_STRIDER_FIREBASE_API_KEY",
    "NEON_STRIDER_FIRESTORE_DATABASE_ID",
    "NEON_STRIDER_GOOGLE_CLIENT_ID",
    "NEON_STRIDER_GOOGLE_CLIENT_SECRET",
];

/// A local build may keep the values in the repo root's `.env.local` (ignored
/// by git) instead of the environment; a variable set in the environment wins.
/// Values are only handed to rustc, never printed.
fn cloud_env() {
    for name in CLOUD_VARS {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let path = Path::new("../.env.local");
    // Only an existing file is watched: Cargo reruns the script on every
    // build for a watched path that does not exist.
    if !path.exists() {
        return;
    }
    println!("cargo:rerun-if-changed=../.env.local");
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    for line in text.lines() {
        let Some((name, value)) = line.trim().split_once('=') else {
            continue;
        };
        let (name, value) = (name.trim(), value.trim().trim_matches('"'));
        if CLOUD_VARS.contains(&name) && std::env::var_os(name).is_none() && !value.is_empty() {
            println!("cargo:rustc-env={name}={value}");
        }
    }
}

fn main() {
    tray_variants();
    cloud_env();
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(APP_COMMANDS)),
    )
    .expect("tauri build step");
}
