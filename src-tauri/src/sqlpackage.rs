use crate::error::AppError;
use crate::model::{Connection, ado_string, ado_value};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use tokio::process::Command;

fn exe_name() -> &'static str {
    if cfg!(windows) { "sqlpackage.exe" } else { "sqlpackage" }
}

/// Where sqlpackage might live, in search order.
pub fn candidates(
    path_var: Option<&OsStr>,
    home: Option<&Path>,
    program_files: Option<&Path>,
) -> Vec<PathBuf> {
    let exe = exe_name();
    let mut v: Vec<PathBuf> = path_var
        .map(|p| std::env::split_paths(p).map(|d| d.join(exe)).collect())
        .unwrap_or_default();
    if let Some(h) = home {
        v.push(h.join(".dotnet").join("tools").join(exe));
    }
    if let (true, Some(pf)) = (cfg!(windows), program_files) {
        for ver in ["170", "160", "150"] {
            v.push(pf.join("Microsoft SQL Server").join(ver).join("DAC").join("bin").join(exe));
        }
    }
    v
}

pub fn locate() -> Option<PathBuf> {
    let path = std::env::var_os("PATH");
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);
    candidates(path.as_deref(), home.as_deref(), pf.as_deref()).into_iter().find(|p| p.is_file())
}

pub fn scrub(output: &str, secrets: &[&str]) -> String {
    secrets.iter().filter(|s| !s.is_empty()).fold(output.to_string(), |o, s| o.replace(s, "***"))
}

/// Escaped ADO form first (it is longer), then the raw password.
pub(crate) fn secrets(c: &Connection) -> Vec<String> {
    c.password.iter().filter(|p| !p.is_empty()).flat_map(|p| [ado_value(p), p.clone()]).collect()
}

/// The scrubbed combined stdout and stderr on success.
async fn run(exe: &Path, args: Vec<String>, step: &str, fail_msg: &str, secrets: &[String]) -> Result<String, AppError> {
    let fail = |message: String, output: Option<String>| AppError::RefreshFailed {
        step: step.into(),
        table: None,
        message,
        output,
    };
    // shortcut: passwords ride on sqlpackage's command line, visible to local processes while it runs; acceptable on a single-user dev laptop.
    let out = Command::new(exe)
        .args(&args)
        .output()
        .await
        .map_err(|e| fail(format!("could not run sqlpackage: {e}"), None))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let text = scrub(&text, &secrets.iter().map(String::as_str).collect::<Vec<_>>());
    if out.status.success() { Ok(text) } else { Err(fail(fail_msg.into(), Some(text))) }
}

pub async fn extract(exe: &Path, source: &Connection, dacpac: &Path) -> Result<String, AppError> {
    let args = vec![
        "/Action:Extract".into(),
        format!("/SourceConnectionString:{}", ado_string(source, &source.database)),
        format!("/TargetFile:{}", dacpac.display()),
        "/p:ExtractAllTableData=false".into(),
        "/p:VerifyExtraction=false".into(),
        "/p:ExtractApplicationScopedObjectsOnly=true".into(),
        "/p:IgnoreUserLoginMappings=true".into(),
        "/p:IgnorePermissions=true".into(),
    ];
    run(exe, args, "extract", "sqlpackage could not extract the source schema.", &secrets(source)).await
}

pub async fn script(exe: &Path, dacpac: &Path, dest: &Connection, out_sql: &Path) -> Result<String, AppError> {
    let args = vec![
        "/Action:Script".into(),
        format!("/SourceFile:{}", dacpac.display()),
        format!("/TargetConnectionString:{}", ado_string(dest, &dest.database)),
        format!("/OutputPath:{}", out_sql.display()),
        "/p:AllowIncompatiblePlatform=true".into(),
        "/p:CreateNewDatabase=false".into(),
        "/p:DropObjectsNotInSource=false".into(),
        "/p:IgnorePermissions=true".into(),
        "/p:IgnoreRoleMembership=true".into(),
        "/p:ExcludeObjectTypes=Users;Logins;RoleMembership;Permissions;DatabaseRoles;ApplicationRoles;Credentials;DatabaseScopedCredentials".into(),
    ];
    run(exe, args, "schema", "sqlpackage could not generate the schema script.", &secrets(dest)).await
}

/// `sqlpackage /Version`, or why it couldn't be read; for the run log.
pub async fn version(exe: &Path) -> String {
    match Command::new(exe).arg("/Version").output().await {
        Ok(out) => format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)).trim().to_string(),
        Err(e) => format!("could not run sqlpackage: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Auth;

    #[test]
    fn candidates_order() {
        let p = std::env::join_paths(["a", "b"]).unwrap();
        let c = candidates(Some(&p), Some(Path::new("/h")), None);
        let exe = exe_name();
        assert_eq!(c[0], Path::new("a").join(exe));
        assert_eq!(c[1], Path::new("b").join(exe));
        assert_eq!(c[2], Path::new("/h").join(".dotnet").join("tools").join(exe));
    }

    #[test]
    fn scrub_hides_ado_escaped_password() {
        let c = Connection {
            server: "s".into(), database: "d".into(), auth: Auth::Sql,
            username: Some("u".into()), password: Some("p;a\"b".into()), trust_server_certificate: true,
        };
        let echoed = format!("bad: {}", ado_string(&c, "d"));
        let out = scrub(&echoed, &secrets(&c).iter().map(String::as_str).collect::<Vec<_>>());
        assert!(!out.contains("a\"\"b") && !out.contains("p;a"), "{out}");
    }

    #[test]
    fn scrub_hides_password() {
        assert_eq!(scrub("Login failed pw=Secr3t;", &["Secr3t", ""]), "Login failed pw=***;");
    }

    #[tokio::test]
    async fn missing_exe_is_refresh_failed() {
        let c = Connection {
            server: "s".into(), database: "d".into(), auth: Auth::Sql,
            username: Some("u".into()), password: Some("pw".into()), trust_server_certificate: true,
        };
        let e = extract(Path::new("/no/such/sqlpackage"), &c, Path::new("x.dacpac")).await.unwrap_err();
        assert!(matches!(e, AppError::RefreshFailed { ref step, .. } if step == "extract"), "{e:?}");
        let e = script(Path::new("/no/such/sqlpackage"), Path::new("x.dacpac"), &c, Path::new("o.sql")).await.unwrap_err();
        assert!(matches!(e, AppError::RefreshFailed { ref step, .. } if step == "schema"), "{e:?}");
    }
}
