use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows_registry::{CLASSES_ROOT, CURRENT_USER, Type};

const CHART_TYPE: &str = "ADRB.ChartStudio.Chart";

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
