//! Windows 시작 시 자동 실행: 작업 스케줄러의 로그온 작업으로 등록한다.
//!
//! HKCU Run 키로 등록하면 Windows가 로그온 뒤 시작 프로그램을 늦게, 하나씩 차례로 실행한다
//! (이 PC에서는 탐색기가 뜨고 약 1분 반 뒤). 로그온 트리거 작업은 로그온하자마자 실행된다.
//! 사용자 본인의 로그온 작업은 관리자 권한 없이 등록할 수 있다.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const TASK_NAME: &str = "Sticky Note";

/// 콘솔 프로그램(schtasks.exe)을 띄울 때 콘솔 창이 보이지 않게 한다.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// 로그온할 때 `exe`를 실행하는 작업 정의.
/// - 배터리 상태와 관계없이 실행하고, 실행 시간 제한(기본 72시간)을 없앤다.
/// - 우선순위 4(보통). 작업 기본값 7은 CPU·디스크 우선순위를 낮춰 노트가 늦게 뜬다.
fn task_xml(user: &str, exe: &Path) -> String {
    let user = xml_escape(user);
    let command = xml_escape(&exe.to_string_lossy());
    let workdir = xml_escape(&exe.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default());
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>로그온하면 Sticky Note를 바로 실행합니다.</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{command}</Command>
      <WorkingDirectory>{workdir}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#
    )
}

fn schtasks_exe() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join("schtasks.exe")
}

/// schtasks.exe를 콘솔 창 없이 실행한다.
fn schtasks(args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let out = Command::new(schtasks_exe())
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("schtasks: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        // 출력은 콘솔 코드 페이지(한국어 Windows는 CP949)라 깨질 수 있다. 종료 코드를 함께 남긴다.
        Err(format!(
            "schtasks exit {:?}: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

fn exists() -> bool {
    schtasks(&["/Query".as_ref(), "/TN".as_ref(), TASK_NAME.as_ref()]).is_ok()
}

/// 지금 실행 중인 exe로 로그온 작업을 등록한다. 이미 있으면 덮어쓴다(exe 위치가 바뀐 경우 포함).
pub fn enable() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let name = std::env::var("USERNAME").map_err(|_| "USERNAME not set".to_string())?;
    let user = match std::env::var("USERDOMAIN") {
        Ok(domain) if !domain.is_empty() => format!("{domain}\\{name}"),
        _ => name,
    };
    // schtasks /XML은 UTF-16 파일을 읽는다(BOM 포함).
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(task_xml(&user, &exe).encode_utf16().flat_map(u16::to_le_bytes));
    let path = std::env::temp_dir().join(format!("sticky-note-task-{}.xml", std::process::id()));
    std::fs::write(&path, bytes).map_err(|e| format!("write {}: {e}", path.display()))?;
    let result = schtasks(&[
        "/Create".as_ref(),
        "/TN".as_ref(),
        TASK_NAME.as_ref(),
        "/XML".as_ref(),
        path.as_os_str(),
        "/F".as_ref(),
    ]);
    let _ = std::fs::remove_file(&path);
    result
}

/// 로그온 작업을 지운다. 없으면 아무 일도 하지 않는다.
pub fn disable() -> Result<(), String> {
    if !exists() {
        return Ok(());
    }
    schtasks(&["/Delete".as_ref(), "/TN".as_ref(), TASK_NAME.as_ref(), "/F".as_ref()])
}

#[cfg(test)]
mod tests {
    use super::task_xml;
    use std::path::Path;

    #[test]
    fn task_xml_escapes_and_fills_paths() {
        let xml = task_xml("PC\\R&D", Path::new("C:\\Apps & Tools\\sticky-note.exe"));
        assert!(xml.contains("<UserId>PC\\R&amp;D</UserId>"));
        assert!(xml.contains("<Command>C:\\Apps &amp; Tools\\sticky-note.exe</Command>"));
        assert!(xml.contains("<WorkingDirectory>C:\\Apps &amp; Tools</WorkingDirectory>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
    }
}
