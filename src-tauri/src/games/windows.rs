use super::{
    catalog::{self, Install},
    library::{prompt_labels, toast_xml},
    model::{Choice, Settings, valid_exe},
};
use anyhow::Result;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager},
    core::{HSTRING, IInspectable, Interface as _},
};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

pub fn scan() -> Vec<Install> {
    let steam = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam")
        .ok()
        .and_then(|k| k.get_value::<String, _>("SteamPath").ok())
        .map(|p| PathBuf::from(p.replace('/', "\\")));
    let epic =
        std::env::var_os("ProgramData").map(|dir| PathBuf::from(dir).join(r"Epic\EpicGamesLauncher\Data\Manifests"));
    catalog::scan(steam, epic)
}

fn image_path(pid: u32, buffer: &mut [u16]) -> Option<String> {
    let mut size = buffer.len() as u32;
    // SAFETY: this handle is owned here, queried with the buffer's actual length and closed once.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let found = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if found == 0 {
            return None;
        }
    }
    String::from_utf16(&buffer[..size as usize]).ok()
}

// A running background helper must not trigger a game prompt. Retain games
// after Alt+Tab until their processes exit.
pub fn active(installs: &[Install], settings: &Settings, mut tracked: Vec<u32>) -> Vec<(u32, String)> {
    let mut foreground = 0;
    // SAFETY: the OS owns the foreground window, and the PID output is writable.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut foreground);
    }
    if foreground != 0 && !tracked.contains(&foreground) {
        tracked.push(foreground);
    }
    let mut buffer = vec![0u16; 32768];
    tracked
        .into_iter()
        .filter_map(|pid| {
            let path = image_path(pid, &mut buffer)?;
            if !valid_exe(&path) {
                return None;
            }
            let lower = path.to_lowercase();
            let known = settings.entries.iter().any(|e| e.path.to_lowercase() == lower)
                || installs.iter().any(|i| i.matches(Path::new(&path)));
            known.then_some((pid, path))
        })
        .collect()
}

pub async fn prompt(app_id: &str, name: &str, path: &str, ru: bool) -> Result<Option<Choice>> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(toast_xml(name, path, ru)))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    let (send, mut receive) = tokio::sync::mpsc::channel(1);
    let clicked = send.clone();
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, args| {
            let action = args
                .ok()?
                .cast::<ToastActivatedEventArgs>()?
                .Arguments()?
                .to_string_lossy();
            let choice = match action.as_str() {
                "direct" => Some(Choice::Direct),
                "ignore" => Some(Choice::Ignore),
                _ => None,
            };
            let _ = clicked.try_send(Ok(choice));
            Ok(())
        },
    ))?;
    toast.Failed(&TypedEventHandler::new(move |_, _| {
        let _ = send.try_send(Err(anyhow::anyhow!("Windows could not display the game notification")));
        Ok(())
    }))?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?;
    notifier.Show(&toast)?;
    let result = tokio::time::timeout(Duration::from_secs(120), receive.recv()).await;
    let _ = notifier.Hide(&toast);
    result.ok().flatten().unwrap_or(Ok(None))
}

// Portable installations may have no registered Start menu shortcut for toasts.
pub async fn dialog(name: &str, path: &str, ru: bool) -> Option<Choice> {
    let (question, direct, later, ignore) = prompt_labels(ru);
    let result = rfd::AsyncMessageDialog::new()
        .set_title(format!("Clash Verge • {name}"))
        .set_description(format!("{question}\n{path}"))
        .set_buttons(rfd::MessageButtons::YesNoCancelCustom(
            later.into(),
            direct.into(),
            ignore.into(),
        ))
        .show()
        .await;
    match result {
        rfd::MessageDialogResult::Custom(label) if label == direct => Some(Choice::Direct),
        rfd::MessageDialogResult::Custom(label) if label == ignore => Some(Choice::Ignore),
        _ => None,
    }
}
