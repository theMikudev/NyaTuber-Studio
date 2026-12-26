#![cfg_attr(windows, windows_subsystem = "windows")]

use nyatuber_studio::{load, pack};
use std::path::PathBuf;

#[cfg(any(test, windows, feature = "preview"))]
mod brand;
#[cfg(windows)]
mod camera;
#[cfg(any(test, windows, feature = "preview"))]
mod controller;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod host;
#[cfg(any(test, windows, feature = "preview"))]
mod panel;
#[cfg(feature = "preview")]
mod preview;
#[cfg(any(test, windows, feature = "preview"))]
mod ui;

fn main() {
    #[cfg(feature = "preview")]
    if std::env::args_os().any(|arg| arg == "--snap" || arg == "--tree") {
        ui::preview();
        return;
    }
    match run() {
        Ok(Some(note)) => message(&note, false),
        Ok(None) => (),
        Err(err) => {
            message(&err, true);
            std::process::exit(1)
        }
    }
}

fn run() -> Result<Option<String>, String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    #[cfg(feature = "preview")]
    if args
        .first()
        .is_some_and(|op| op == "--render" || op == "--movie" || op == "--trace")
    {
        return preview::render(&args).map(|_| None);
    }
    match args.as_slice() {
        [op, src, dest, name] if op == "--pack" => {
            pack(src.as_ref(),dest.as_ref(),name.to_str().ok_or("Ungültiger Name")?)?;
            Ok(Some("NyaTube-Datei erstellt.".into()))
        },
        [op, path] if op == "--check" => {
            let model = load(path.as_ref())?;
            Ok(Some(format!("{} · NYATUBE v1 · {} Bytes GLB · geprüft",model.name,model.glb.len())))
        }
        [] | [_] => start(args.first().map(PathBuf::from)).map(|_|None),
        _ => Err("NyaTuber-Studio.exe [Modell.nyatube]\n--pack Vorlage.glb Ausgabe.nyatube Name\n--check Modell.nyatube".into())
    }
}

#[cfg(windows)]
fn start(path: Option<PathBuf>) -> Result<(), String> {
    desktop::run(path).map_err(|e|format!("NyaTuber Studio konnte nicht starten. Bitte prüfe den Grafiktreiber und die Windows-Version.\n\n{e}"))
}

#[cfg(windows)]
fn message(text: &str, error: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION,
    };
    let text: Vec<_> = text.encode_utf16().chain([0]).collect();
    let title: Vec<_> = "NyaTuber Studio".encode_utf16().chain([0]).collect();
    // Both UTF-16 buffers remain valid for the duration of this modal call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            if error {
                MB_ICONERROR
            } else {
                MB_ICONINFORMATION
            },
        );
    }
}

#[cfg(not(windows))]
fn start(_: Option<PathBuf>) -> Result<(), String> {
    Err("Das Studio läuft auf Windows. Hier stehen --pack und --check zur Verfügung.".into())
}
#[cfg(not(windows))]
fn message(text: &str, _: bool) {
    println!("{text}");
}
