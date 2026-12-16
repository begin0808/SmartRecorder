use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;

use serde::{Deserialize, Serialize};
use windows::core::Interface;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    eConsole, eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioAppInfo {
    pub pid: u32,
    pub exe_name: String,
    pub display_name: String,
    pub window_title: String,
    pub window_titles: Vec<String>,
    pub is_playing: bool,
    pub has_audio_session: bool,
    pub is_media_or_browser: bool,
}

struct ProcNode {
    parent_pid: u32,
    exe_name: String,
}

fn snapshot_processes() -> HashMap<u32, ProcNode> {
    let mut map = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return map;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_name = OsString::from_wide(&entry.szExeFile[..len])
                    .to_string_lossy()
                    .into_owned();
                map.insert(
                    entry.th32ProcessID,
                    ProcNode {
                        parent_pid: entry.th32ParentProcessID,
                        exe_name,
                    },
                );
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    map
}

/// Climb up parent chain while executable name is identical, so multi-process apps
/// (Chrome, Edge, Electron/BAND, Discord) map cleanly to their root process tree.
fn find_root_pid(pid: u32, procs: &HashMap<u32, ProcNode>) -> u32 {
    let Some(start) = procs.get(&pid) else {
        return pid;
    };
    let target_exe = start.exe_name.to_lowercase();
    let mut curr = pid;
    let mut visited = HashSet::new();
    visited.insert(curr);
    for _ in 0..16 {
        let Some(node) = procs.get(&curr) else {
            break;
        };
        let parent = node.parent_pid;
        if parent == 0 || visited.contains(&parent) {
            break;
        }
        if let Some(pnode) = procs.get(&parent) {
            if pnode.exe_name.to_lowercase() == target_exe {
                curr = parent;
                visited.insert(curr);
                continue;
            }
        }
        break;
    }
    curr
}

fn friendly_name_from_exe(exe_name: &str) -> String {
    let stem = exe_name
        .strip_suffix(".exe")
        .or_else(|| exe_name.strip_suffix(".EXE"))
        .unwrap_or(exe_name);
    match stem.to_lowercase().as_str() {
        "chrome" => "Google Chrome".to_string(),
        "msedge" => "Microsoft Edge".to_string(),
        "firefox" => "Firefox".to_string(),
        "brave" => "Brave Browser".to_string(),
        "opera" => "Opera".to_string(),
        "vivaldi" => "Vivaldi".to_string(),
        "band" => "BAND".to_string(),
        "line" => "LINE".to_string(),
        "linecall" => "LINE 通話".to_string(),
        "discord" => "Discord".to_string(),
        "spotify" => "Spotify".to_string(),
        "telegram" => "Telegram".to_string(),
        "ms-teams" | "teams" => "Microsoft Teams".to_string(),
        "zoom" => "Zoom".to_string(),
        "vlc" => "VLC Media Player".to_string(),
        "potplayermini64" | "potplayermini" => "PotPlayer".to_string(),
        _ => {
            let mut chars = stem.chars();
            match chars.next() {
                None => stem.to_string(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        }
    }
}

fn is_priority_media_or_browser(exe_lower: &str) -> bool {
    matches!(
        exe_lower,
        "chrome.exe"
            | "msedge.exe"
            | "firefox.exe"
            | "brave.exe"
            | "opera.exe"
            | "vivaldi.exe"
            | "band.exe"
            | "line.exe"
            | "linecall.exe"
            | "discord.exe"
            | "spotify.exe"
            | "telegram.exe"
            | "ms-teams.exe"
            | "teams.exe"
            | "zoom.exe"
            | "vlc.exe"
            | "potplayermini64.exe"
            | "potplayermini.exe"
            | "kkbox.exe"
    )
}

fn is_ignored_exe(exe_lower: &str) -> bool {
    matches!(
        exe_lower,
        "explorer.exe"
            | "applicationframehost.exe"
            | "textinputhost.exe"
            | "shellexperiencehost.exe"
            | "searchhost.exe"
            | "startmenuexperiencehost.exe"
            | "systemsettings.exe"
            | "lockapp.exe"
            | "svchost.exe"
            | "dwm.exe"
            | "audiodg.exe"
            | "sonara.exe"
    )
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return BOOL(1);
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let copied = GetWindowTextW(hwnd, &mut buf);
    if copied <= 0 {
        return BOOL(1);
    }
    let title = OsString::from_wide(&buf[..copied as usize])
        .to_string_lossy()
        .trim()
        .to_string();
    if title.is_empty() || title == "Program Manager" || title == "Windows Input Experience" {
        return BOOL(1);
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid != 0 {
        let out = &mut *(lparam.0 as *mut Vec<(u32, String)>);
        out.push((pid, title));
    }
    BOOL(1)
}

pub fn list_audio_apps() -> Result<Vec<AudioAppInfo>, String> {
    let self_pid = std::process::id();
    let procs = snapshot_processes();
    let self_root = find_root_pid(self_pid, &procs);

    // 1. Collect active WASAPI audio sessions
    let mut audio_sessions: HashMap<u32, bool> = HashMap::new(); // root_pid -> is_playing
    unsafe {
        let com_init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let need_uninit = com_init.is_ok();

        if let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        {
            if let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) {
                if let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) {
                    if let Ok(session_enum) = manager.GetSessionEnumerator() {
                        if let Ok(count) = session_enum.GetCount() {
                            for i in 0..count {
                                if let Ok(ctrl) = session_enum.GetSession(i) {
                                    if let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() {
                                        if let Ok(pid) = ctrl2.GetProcessId() {
                                            if pid == 0 {
                                                continue;
                                            }
                                            let root = find_root_pid(pid, &procs);
                                            if root == self_root {
                                                continue;
                                            }
                                            let is_active = ctrl
                                                .GetState()
                                                .map(|s| s == AudioSessionStateActive)
                                                .unwrap_or(false);
                                            let peak = ctrl
                                                .cast::<IAudioMeterInformation>()
                                                .and_then(|m| m.GetPeakValue())
                                                .unwrap_or(0.0);
                                            let playing = is_active && peak > 0.001;
                                            let entry = audio_sessions.entry(root).or_insert(false);
                                            if playing {
                                                *entry = true;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if need_uninit {
            CoUninitialize();
        }
    }

    // 2. Collect ALL visible top-level windows per root PID
    let mut raw_windows: Vec<(u32, String)> = Vec::new();
    unsafe {
        let ptr = &mut raw_windows as *mut Vec<(u32, String)> as isize;
        let _ = EnumWindows(Some(enum_windows_proc), LPARAM(ptr));
    }

    let mut titles_by_root: HashMap<u32, Vec<String>> = HashMap::new();
    for (pid, title) in raw_windows {
        let root = find_root_pid(pid, &procs);
        if root == self_root {
            continue;
        }
        let list = titles_by_root.entry(root).or_default();
        if !list.contains(&title) {
            list.push(title);
        }
    }

    // 3. Merge into unique app list
    let mut all_roots: HashSet<u32> = HashSet::new();
    all_roots.extend(audio_sessions.keys().copied());
    all_roots.extend(titles_by_root.keys().copied());

    let mut apps = Vec::new();
    for root_pid in all_roots {
        let Some(pnode) = procs.get(&root_pid) else {
            continue;
        };
        let exe_lower = pnode.exe_name.to_lowercase();
        let has_audio = audio_sessions.contains_key(&root_pid);
        let is_playing = audio_sessions.get(&root_pid).copied().unwrap_or(false);

        if !has_audio && is_ignored_exe(&exe_lower) {
            continue;
        }
        if exe_lower == "sonara.exe" {
            continue;
        }

        let display_name = friendly_name_from_exe(&pnode.exe_name);
        let window_titles = titles_by_root.remove(&root_pid).unwrap_or_default();
        let window_title = if window_titles.is_empty() {
            pnode.exe_name.clone()
        } else {
            window_titles.join("  ·  ")
        };
        let is_media_or_browser = is_priority_media_or_browser(&exe_lower);

        apps.push(AudioAppInfo {
            pid: root_pid,
            exe_name: pnode.exe_name.clone(),
            display_name,
            window_title,
            window_titles,
            is_playing,
            has_audio_session: has_audio,
            is_media_or_browser,
        });
    }

    apps.sort_by(|a, b| {
        b.is_playing
            .cmp(&a.is_playing)
            .then_with(|| b.is_media_or_browser.cmp(&a.is_media_or_browser))
            .then_with(|| b.has_audio_session.cmp(&a.has_audio_session))
            .then_with(|| {
                a.display_name
                    .to_lowercase()
                    .cmp(&b.display_name.to_lowercase())
            })
    });

    Ok(apps)
}
