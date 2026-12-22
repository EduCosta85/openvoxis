#[cfg(any(target_os = "macos", test))]
fn utilization(raw: &str) -> Option<u32> {
    raw.split("\"Device Utilization %\"=")
        .skip(1)
        .filter_map(|part| {
            part.split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse::<u32>()
                .ok()
        })
        .filter(|n| *n <= 100)
        .max()
}

#[cfg(target_os = "macos")]
pub fn sample() -> Option<u32> {
    let output = std::process::Command::new("/usr/sbin/ioreg")
        .args(["-r", "-d", "1", "-c", "IOAccelerator", "-l"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    utilization(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(target_os = "windows")]
pub fn sample() -> Option<u32> {
    use std::os::windows::process::CommandExt;
    let script = r#"
$ErrorActionPreference='Stop'
$rows=Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -OperationTimeoutSec 3
$engines=$rows | Group-Object { $_.Name -replace '^pid_\d+_', '' } | ForEach-Object {
   ($_.Group | Measure-Object -Property UtilizationPercentage -Sum).Sum
}
if ($null -ne $engines) { [Math]::Min(100,[int](($engines|Measure-Object -Maximum).Maximum)) }
"#;
    let output = std::process::Command::new("powershell.exe")
        .creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|v| *v <= 100)
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn sample() -> Option<u32> {
    None
}

#[test]
fn reads_busiest_device_and_distinguishes_missing_data() {
    assert_eq!(
        utilization(r#""Device Utilization %"=0,"Tiler Utilization %"=20"#),
        Some(0)
    );
    assert_eq!(
        utilization(r#""Device Utilization %"=12,"Device Utilization %"=80"#),
        Some(80)
    );
    assert_eq!(utilization("unsupported"), None);
    assert_eq!(utilization(r#""Device Utilization %"=1000"#), None);
}
