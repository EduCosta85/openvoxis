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
    query_gpu(include_str!("../../../../native/windows/gpu.ps1"))
}

#[cfg(target_os = "windows")]
fn query_gpu(script: &str) -> Option<u32> {
    use std::os::windows::process::CommandExt;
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

#[cfg(all(test, target_os = "windows"))]
#[test]
fn gpu_groups_processes_per_engine_and_rejects_missing_samples() {
    let script = include_str!("../../../../native/windows/gpu.ps1");
    for (rows, expected) in [
        ("@()",None),
        ("[pscustomobject]@{Name='pid_1_gpu0';UtilizationPercentage=$null}",None),
        ("[pscustomobject]@{Name='pid_1_gpu0';UtilizationPercentage=0}",Some(0)),
        ("@([pscustomobject]@{Name='pid_1_gpu0';UtilizationPercentage=31},[pscustomobject]@{Name='pid_2_gpu0';UtilizationPercentage=33},[pscustomobject]@{Name='pid_1_gpu1';UtilizationPercentage=50})",Some(64)),
        ("[pscustomobject]@{Name='pid_1_gpu0';UtilizationPercentage=101}",Some(100)),
    ]{
        let fixture=format!("function Get-CimInstance {{ {rows} }}\n{script}");
        assert_eq!(query_gpu(&fixture),expected);
    }
}
