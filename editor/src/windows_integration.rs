use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify},
            WindowsAndMessaging::{ICON_BIG, ICON_SMALL, LoadIconW, SendMessageW, WM_SETICON},
        },
    },
    core::PCWSTR,
};
use windows_registry::{CLASSES_ROOT, CURRENT_USER, Type};

mod file_drop;
pub use file_drop::install_file_drop;

const CHART_TYPE: &str = "ADRB.ChartStudio.Chart";

pub fn set_ime_enabled(window: HWND, enabled: bool) {
    use windows::Win32::UI::Input::Ime::{HIMC, IACE_DEFAULT, ImmAssociateContextEx};
    let flags = if enabled { IACE_DEFAULT } else { 0 };
    unsafe {
        let _ = ImmAssociateContextEx(window, HIMC::default(), flags);
    }
}

pub fn set_window_icon(window: HWND) {
    unsafe {
        if let Ok(module) = GetModuleHandleW(None)
            && let Ok(icon) = LoadIconW(Some(module.into()), PCWSTR(1 as _))
        {
            for size in [ICON_SMALL, ICON_BIG] {
                SendMessageW(
                    window,
                    WM_SETICON,
                    Some(WPARAM(size as usize)),
                    Some(LPARAM(icon.0 as isize)),
                );
            }
        }
    }
}

pub fn register_adofai() -> Result<(), Box<dyn std::error::Error>> {
    let executable = std::env::current_exe()?;
    let classes = CURRENT_USER.create(r"Software\Classes")?;
    let chart = classes.create(CHART_TYPE)?;
    chart.set_string("", "红与蓝之舞谱面")?;
    chart
        .create("DefaultIcon")?
        .set_string("", format!("\"{}\",0", executable.display()))?;
    chart
        .create(r"shell\open\command")?
        .set_string("", format!("\"{}\" \"%1\"", executable.display()))?;
    let extension = classes.create(".adofai")?;
    extension
        .create("OpenWithProgids")?
        .set_bytes(CHART_TYPE, Type::Other(0), &[])?;
    if CLASSES_ROOT
        .open(".adofai")
        .and_then(|key| key.get_string(""))
        .map_or(true, |value| value.is_empty())
    {
        extension.set_string("", CHART_TYPE)?;
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}
