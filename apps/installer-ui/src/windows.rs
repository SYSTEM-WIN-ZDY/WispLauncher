// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    env, fs,
    io::Write,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

use native_windows_gui as nwg;
use serde::{Deserialize, Serialize};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::{GetExitCodeProcess, WaitForSingleObject},
        UI::Shell::{
            SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
        },
        UI::WindowsAndMessaging::SW_HIDE,
    },
    core::PCWSTR,
};
const MAIN_BINARY_NAME: &str = "WispLauncher.exe";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Bootstrap {
    pub(crate) version: String,
    pub(crate) install_dir: String,
    pub(crate) resource_dir: String,
    pub(crate) fresh_install: bool,
    /// The association choices the existing installation recorded, so the
    /// options page starts from what the user picked last time instead of
    /// re-enabling something they turned off.
    pub(crate) file_association: bool,
    pub(crate) schematic_file_association: bool,
    pub(crate) language: Language,
    pub(crate) logo_data_url: String,
    pub(crate) uninstall: bool,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Language {
    En,
    ZhCn,
}

#[derive(Debug)]
pub(crate) struct Arguments {
    pub(crate) installer: PathBuf,
    pub(crate) bootstrap: Bootstrap,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstallRequest {
    pub(crate) install_dir: String,
    pub(crate) resource_dir: String,
    pub(crate) desktop_shortcut: bool,
    #[serde(default = "default_file_association")]
    pub(crate) file_association: bool,
    #[serde(default = "default_file_association")]
    pub(crate) schematic_file_association: bool,
    pub(crate) launch_after: bool,
}

fn default_file_association() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UninstallRequest {
    pub(crate) delete_app_data: bool,
}

#[derive(Debug)]
pub(crate) struct InstallFailure {
    pub(crate) exit_code: Option<i32>,
    pub(crate) message: String,
}

enum InstallerProcess {
    Direct(std::process::Child),
    Elevated(HANDLE),
}

impl InstallerProcess {
    fn try_wait(&mut self) -> std::io::Result<Option<i32>> {
        match self {
            Self::Direct(child) => child
                .try_wait()
                .map(|status| status.map(|status| status.code().unwrap_or(1))),
            Self::Elevated(process) => {
                match unsafe { WaitForSingleObject(*process, 0) } {
                    WAIT_OBJECT_0 => {
                        let mut exit_code = 0;
                        unsafe {
                            GetExitCodeProcess(*process, &raw mut exit_code)
                        }
                        .map_err(windows_error)?;
                        let process = std::mem::take(process);
                        let _ = unsafe { CloseHandle(process) };
                        Ok(Some(exit_code as i32))
                    }
                    WAIT_TIMEOUT => Ok(None),
                    _ => Err(std::io::Error::last_os_error()),
                }
            }
        }
    }
}

impl Drop for InstallerProcess {
    fn drop(&mut self) {
        if let Self::Elevated(process) = self
            && !process.is_invalid()
        {
            let _ = unsafe { CloseHandle(*process) };
        }
    }
}

pub(crate) fn parse_arguments() -> Result<Arguments, String> {
    parse_arguments_from(env::args_os().skip(1))
}

fn parse_arguments_from<I>(arguments: I) -> Result<Arguments, String>
where
    I: IntoIterator<Item = std::ffi::OsString>,
{
    let mut args = arguments.into_iter();
    let mut installer = None;
    let mut version = None;
    let mut install_dir = None;
    let mut resource_dir = None;
    let mut fresh_install = true;
    let mut file_association = true;
    let mut schematic_file_association = true;
    let mut uninstall = false;
    let mut language = Language::En;

    while let Some(argument) = args.next() {
        let value = args.next().ok_or_else(|| {
            format!("missing value for {}", argument.to_string_lossy())
        })?;
        match argument.to_string_lossy().as_ref() {
            "--installer" => installer = Some(PathBuf::from(value)),
            "--uninstaller" => {
                installer = Some(PathBuf::from(value));
                uninstall = true;
            }
            "--version" => version = Some(value.to_string_lossy().into_owned()),
            "--install-dir" => {
                install_dir = Some(value.to_string_lossy().into_owned())
            }
            "--resource-dir" => {
                resource_dir = Some(value.to_string_lossy().into_owned())
            }
            "--fresh-install" => fresh_install = value != "0",
            "--file-association" => file_association = value != "0",
            "--schematic-file-association" => {
                schematic_file_association = value != "0";
            }
            "--language" => {
                language = if value == "2052" {
                    Language::ZhCn
                } else {
                    Language::En
                };
            }
            unknown => return Err(format!("unknown argument: {unknown}")),
        }
    }

    let installer =
        installer.ok_or_else(|| "missing --installer".to_string())?;
    if !installer.is_file() {
        return Err("installer executable does not exist".to_string());
    }
    if uninstall {
        validate_uninstall_directory(Path::new(
            install_dir.as_deref().unwrap_or_default(),
        ))
        .map_err(|error| error.message)?;
    }

    Ok(Arguments {
        installer,
        bootstrap: Bootstrap {
            version: version.unwrap_or_default(),
            install_dir: install_dir.unwrap_or_default(),
            resource_dir: resource_dir.unwrap_or_default(),
            fresh_install,
            file_association,
            schematic_file_association,
            language,
            logo_data_url: String::new(),
            uninstall,
        },
    })
}

pub(crate) fn validate_request(
    request: &InstallRequest,
    fresh_install: bool,
) -> Result<(), (&'static str, &'static str)> {
    let install_dir = PathBuf::from(request.install_dir.trim());
    if !install_dir.is_absolute() || request.install_dir.contains('"') {
        return Err(("install", "absolutePath"));
    }

    if !fresh_install {
        return Ok(());
    }

    let resource_dir = PathBuf::from(request.resource_dir.trim());
    if !resource_dir.is_absolute() || request.resource_dir.contains('"') {
        return Err(("resource", "absolutePath"));
    }
    if resource_dir.parent().is_none() {
        return Err(("resource", "driveRoot"));
    }

    let install_key = normalized_path_key(&install_dir);
    let resource_key = normalized_path_key(&resource_dir);
    if resource_key == install_key
        || resource_key.starts_with(&format!("{install_key}\\"))
    {
        return Err(("resource", "insideInstall"));
    }

    if fs::create_dir_all(&resource_dir).is_err() {
        return Err(("resource", "notWritable"));
    }
    let write_test = resource_dir
        .join(format!(".axolotl-write-test-{}", std::process::id()));
    if fs::write(&write_test, b"Axolotl Launcher").is_err() {
        return Err(("resource", "notWritable"));
    }
    let _ = fs::remove_file(write_test);

    Ok(())
}

fn normalized_path_key(path: &Path) -> String {
    path.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .replace('/', "\\")
        .to_lowercase()
}

pub(crate) fn launch_main_process(install_dir: &Path) -> Result<(), String> {
    Command::new(install_dir.join(MAIN_BINARY_NAME))
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub(crate) fn start_install(
    installer: PathBuf,
    request: InstallRequest,
    sender: nwg::NoticeSender,
    shared: crate::native_ui::Shared,
) {
    let status_path = env::temp_dir().join(format!(
        "axolotl-installer-{}-{}.status",
        std::process::id(),
        thread_id_suffix()
    ));
    let _ = fs::remove_file(&status_path);

    let result = match spawn_installer(&installer, &request, &status_path) {
        Ok(mut child) => {
            wait_for_installer(&mut child, &status_path, &sender, &shared)
        }
        Err(error) => Err(InstallFailure {
            exit_code: None,
            message: error.to_string(),
        }),
    }
    .and_then(|()| {
        crate::executable_install::check(
            &Path::new(&request.install_dir).join(MAIN_BINARY_NAME),
        )
        .map_err(|message| InstallFailure {
            exit_code: Some(0),
            message,
        })
    });
    let _ = fs::remove_file(status_path);
    if let Ok(mut state) = shared.lock() {
        state.finished = Some(result);
    }
    sender.notice();
}

pub(crate) fn start_uninstall(
    uninstaller: PathBuf,
    install_dir: PathBuf,
    request: UninstallRequest,
    sender: nwg::NoticeSender,
    shared: crate::native_ui::Shared,
    _uninstall: bool,
) {
    let status_path = env::temp_dir().join(format!(
        "axolotl-uninstaller-{}-{}.status",
        std::process::id(),
        thread_id_suffix()
    ));
    let _ = fs::remove_file(&status_path);
    let result =
        spawn_uninstaller(&uninstaller, &install_dir, &request, &status_path)
            .and_then(|mut process| {
                match wait_for_installer(
                    &mut process,
                    &status_path,
                    &sender,
                    &shared,
                ) {
                    Ok(()) => uninstall_result(0, &status_path, &install_dir),
                    Err(error) => match error.exit_code {
                        Some(code) => {
                            uninstall_result(code, &status_path, &install_dir)
                        }
                        None => Err(error),
                    },
                }
            });
    let _ = fs::remove_file(status_path);
    if let Ok(mut state) = shared.lock() {
        state.finished = Some(result);
    }
    sender.notice();
}

fn spawn_uninstaller(
    uninstaller: &Path,
    install_dir: &Path,
    request: &UninstallRequest,
    status_path: &Path,
) -> Result<InstallerProcess, InstallFailure> {
    let args = uninstaller_arguments(install_dir, request, status_path)?;
    let result = if install_dir_requires_elevation(install_dir) {
        elevated_installer_process(uninstaller, &args)
            .map(InstallerProcess::Elevated)
    } else {
        let mut command = Command::new(uninstaller);
        for argument in args {
            command.raw_arg(argument);
        }
        command.spawn().map(InstallerProcess::Direct)
    };
    result.map_err(|error| InstallFailure {
        exit_code: None,
        message: error.to_string(),
    })
}

fn validate_uninstall_directory(
    install_dir: &Path,
) -> Result<(), InstallFailure> {
    if !install_dir.is_absolute()
        || install_dir.parent().is_none()
        || install_dir
            .to_string_lossy()
            .contains(['"', '\r', '\n', '\0'])
    {
        return Err(InstallFailure {
            exit_code: None,
            message:
                "The uninstaller did not receive a valid installation directory"
                    .to_string(),
        });
    }
    Ok(())
}

fn uninstaller_arguments(
    install_dir: &Path,
    request: &UninstallRequest,
    status_path: &Path,
) -> Result<Vec<String>, InstallFailure> {
    validate_uninstall_directory(install_dir)?;
    let mut args = vec![
        "/S".to_string(),
        "/UI_CHILD".to_string(),
        nsis_value_option("STATUS_FILE", &status_path.to_string_lossy()),
    ];
    if request.delete_app_data {
        args.push("/DELETE_APP_DATA".to_string());
    }
    // NSIS consumes the entire remaining command line as this unquoted path.
    // It also disables the copy-and-relaunch step, so we wait for the actual core.
    args.push(format!("_?={}", install_dir.display()));
    Ok(args)
}

fn uninstall_result(
    exit_code: i32,
    status_path: &Path,
    install_dir: &Path,
) -> Result<(), InstallFailure> {
    let status = read_installer_status(status_path).unwrap_or_default();
    if exit_code != 0 || status.trim() != "100" {
        return Err(InstallFailure {
            exit_code: Some(exit_code),
            message: if let Some(message) = status.trim().strip_prefix("error:")
            {
                message.to_string()
            } else {
                "The uninstallation core did not confirm completion".to_string()
            },
        });
    }
    for filename in [MAIN_BINARY_NAME, "uninstall.exe"] {
        let path = install_dir.join(filename);
        match path.try_exists() {
            Ok(false) => {}
            Ok(true) => {
                return Err(InstallFailure {
                    exit_code: Some(exit_code),
                    message: format!(
                        "Uninstallation left '{}' on disk",
                        path.display()
                    ),
                });
            }
            Err(error) => {
                return Err(InstallFailure {
                    exit_code: Some(exit_code),
                    message: format!(
                        "Could not verify '{}': {error}",
                        path.display()
                    ),
                });
            }
        }
    }
    Ok(())
}

fn spawn_installer(
    installer: &Path,
    request: &InstallRequest,
    status_path: &Path,
) -> std::io::Result<InstallerProcess> {
    let arguments = installer_arguments(request, status_path);
    if install_dir_requires_elevation(Path::new(request.install_dir.trim())) {
        return elevated_installer_process(installer, &arguments)
            .map(InstallerProcess::Elevated);
    }

    let mut command = Command::new(installer);
    for argument in arguments {
        command.raw_arg(argument);
    }
    command.spawn().map(InstallerProcess::Direct)
}

fn installer_arguments(
    request: &InstallRequest,
    status_path: &Path,
) -> Vec<String> {
    let mut arguments = vec![
        "/S".to_string(),
        nsis_value_option("INSTALL_DIR", request.install_dir.trim()),
        nsis_value_option("RESOURCE_DIR", request.resource_dir.trim()),
        nsis_value_option("STATUS_FILE", &status_path.to_string_lossy()),
        "/NO_RUN_AFTER_INSTALL".to_string(),
    ];
    if !request.desktop_shortcut {
        arguments.push("/NO_DESKTOP_SHORTCUT".to_string());
    }
    arguments.push(
        if request.file_association {
            "/FILE_ASSOCIATION"
        } else {
            "/NO_FILE_ASSOCIATION"
        }
        .to_string(),
    );
    arguments.push(
        if request.schematic_file_association {
            "/SCHEMATIC_FILE_ASSOCIATION"
        } else {
            "/NO_SCHEMATIC_FILE_ASSOCIATION"
        }
        .to_string(),
    );
    arguments
}

fn install_dir_requires_elevation(install_dir: &Path) -> bool {
    let Some(existing_directory) =
        install_dir.ancestors().find(|candidate| candidate.is_dir())
    else {
        return true;
    };

    let write_test = existing_directory.join(format!(
        ".axolotl-install-write-test-{}-{}",
        std::process::id(),
        thread_id_suffix(),
    ));
    let can_write = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&write_test)
        .and_then(|mut file| file.write_all(b"Axolotl Launcher"))
        .is_ok();
    let removed = fs::remove_file(&write_test).is_ok();

    !(can_write && removed)
}

fn elevated_installer_process(
    installer: &Path,
    arguments: &[String],
) -> std::io::Result<HANDLE> {
    let verb = wide_null("runas");
    let installer = wide_null(installer.as_os_str());
    let arguments = wide_null(arguments.join(" "));
    let mut execute_info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(installer.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    unsafe { ShellExecuteExW(&raw mut execute_info) }.map_err(windows_error)?;
    if execute_info.hProcess.is_invalid() {
        return Err(std::io::Error::other(
            "elevated installer did not return a process handle",
        ));
    }

    Ok(execute_info.hProcess)
}

fn wide_null(value: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;

    value.as_ref().encode_wide().chain(Some(0)).collect()
}

fn windows_error(error: windows::core::Error) -> std::io::Error {
    const FACILITY_WIN32: i32 = 7;

    let hr = error.code();
    let raw = hr.0;

    // If this is a Win32 error (FACILITY_WIN32), extract the underlying Win32 error code
    let facility = (raw >> 16) & 0x1fff;
    if facility == FACILITY_WIN32 {
        let win32_code = raw & 0xFFFF;
        std::io::Error::from_raw_os_error(win32_code)
    } else {
        // Fall back to using the HRESULT value as a raw OS error code when representable
        std::io::Error::from_raw_os_error(raw)
    }
}

fn nsis_value_option(name: &str, value: &str) -> String {
    format!(r#"/{name}="{value}""#)
}

fn read_installer_status(status_path: &Path) -> std::io::Result<String> {
    let bytes = fs::read(status_path)?;
    if let Some(bytes) = bytes.strip_prefix(&[0xff, 0xfe]) {
        if bytes.len() % 2 != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Incomplete uninstaller status",
            ));
        }
        let words: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16(&words).map_err(|error| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, error)
        })
    } else {
        String::from_utf8(bytes).map_err(|error| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, error)
        })
    }
}

fn wait_for_installer(
    process: &mut InstallerProcess,
    status_path: &Path,
    sender: &nwg::NoticeSender,
    shared: &crate::native_ui::Shared,
) -> Result<(), InstallFailure> {
    let mut last_progress = 0;
    loop {
        if let Ok(value) = read_installer_status(status_path)
            && let Ok(progress) = value.trim().parse::<u8>()
            && progress != last_progress
        {
            last_progress = progress;
            if let Ok(mut state) = shared.lock() {
                state.progress = progress.min(99);
                state.message = "Installing...".into();
            }
            sender.notice();
        }

        match process.try_wait() {
            Ok(Some(exit_code)) => return installer_result(exit_code),
            Ok(None) => thread::sleep(Duration::from_millis(120)),
            Err(error) => {
                return Err(InstallFailure {
                    exit_code: None,
                    message: error.to_string(),
                });
            }
        }
    }
}

fn installer_result(exit_code: i32) -> Result<(), InstallFailure> {
    if exit_code == 0 {
        Ok(())
    } else {
        Err(InstallFailure {
            exit_code: Some(exit_code),
            message: "The NSIS installation core returned an error".to_string(),
        })
    }
}

fn thread_id_suffix() -> String {
    format!("{:?}", thread::current().id())
        .replace("ThreadId(", "")
        .replace(')', "")
}

#[cfg(test)]
mod tests {
    use super::{
        InstallRequest, MAIN_BINARY_NAME, UninstallRequest,
        install_dir_requires_elevation, installer_arguments,
        launch_main_process, nsis_value_option, parse_arguments_from,
        uninstall_result, uninstaller_arguments, wide_null,
    };
    use std::{
        ffi::OsString,
        fs,
        os::windows::fs::OpenOptionsExt,
        path::PathBuf,
        thread,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn dialog_location_falls_back_to_existing_parent() {
        let existing = std::env::temp_dir();
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time should be after Unix epoch")
            .as_nanos();
        let missing = existing
            .join(format!("axolotl-installer-ui-{unique}"))
            .join("nested");
        assert!(!missing.exists());

        assert_eq!(dialog_initial_location(&missing), Some(existing));
    }

    #[test]
    fn install_request_includes_launch_after_choice() {
        let request: InstallRequest = serde_json::from_str(
            r#"{"installDir":"C:\\Axolotl","resourceDir":"C:\\AxolotlData","desktopShortcut":true,"launchAfter":true}"#,
        )
        .expect("install request should deserialize");

        assert!(request.launch_after);
        assert!(request.file_association);
        assert!(request.schematic_file_association);
    }

    #[test]
    fn arguments_carry_the_recorded_association_choices() {
        let installer =
            std::env::current_exe().expect("the test binary has a path");
        let arguments = parse_arguments_from([
            OsString::from("--installer"),
            installer.into_os_string(),
            OsString::from("--fresh-install"),
            OsString::from("0"),
            OsString::from("--file-association"),
            OsString::from("1"),
            OsString::from("--schematic-file-association"),
            OsString::from("0"),
        ])
        .expect("arguments should parse");

        assert!(!arguments.bootstrap.fresh_install);
        assert!(arguments.bootstrap.file_association);
        assert!(!arguments.bootstrap.schematic_file_association);
    }

    #[test]
    fn installer_arguments_follow_the_file_association_choice() {
        let request =
            |file_association, schematic_file_association| InstallRequest {
                install_dir: r"C:\Axolotl".to_string(),
                resource_dir: r"C:\AxolotlData".to_string(),
                desktop_shortcut: true,
                file_association,
                schematic_file_association,
                launch_after: false,
            };
        let status = PathBuf::from(r"C:\Temp\install.status");

        assert!(
            installer_arguments(&request(true, true), &status)
                .contains(&"/FILE_ASSOCIATION".to_string())
        );
        assert!(
            installer_arguments(&request(false, false), &status)
                .contains(&"/NO_FILE_ASSOCIATION".to_string())
        );
        assert!(
            installer_arguments(&request(true, true), &status)
                .contains(&"/SCHEMATIC_FILE_ASSOCIATION".to_string())
        );
        assert!(
            installer_arguments(&request(false, false), &status)
                .contains(&"/NO_SCHEMATIC_FILE_ASSOCIATION".to_string())
        );
    }

    #[test]
    fn nsis_option_keeps_name_outside_quoted_value() {
        assert_eq!(
            nsis_value_option(
                "INSTALL_DIR",
                r"C:\Program Files\Axolotl Launcher",
            ),
            r#"/INSTALL_DIR="C:\Program Files\Axolotl Launcher""#,
        );
    }

    #[test]
    fn uninstall_directory_is_the_last_unquoted_argument() {
        for directory in [
            r"C:\Program Files\Axolotl Launcher",
            "D:\\游戏\\Axolotl Launcher\\",
        ] {
            for delete_app_data in [false, true] {
                let args = uninstaller_arguments(
                    &PathBuf::from(directory),
                    &UninstallRequest { delete_app_data },
                    &PathBuf::from(r"C:\Temp Folder\uninstall.status"),
                )
                .unwrap();
                assert_eq!(args.last().unwrap(), &format!("_?={directory}"));
                assert!(args.contains(&"/UI_CHILD".to_string()));
                assert_eq!(
                    args.contains(&"/DELETE_APP_DATA".to_string()),
                    delete_app_data
                );
            }
        }
    }

    #[test]
    fn uninstall_rejects_missing_relative_root_and_quoted_directories() {
        for directory in ["", "relative", r"C:\", "C:\\bad\"path"] {
            assert!(
                uninstaller_arguments(
                    &PathBuf::from(directory),
                    &UninstallRequest {
                        delete_app_data: false
                    },
                    &PathBuf::from(r"C:\Temp\uninstall.status"),
                )
                .is_err()
            );
        }
    }

    #[test]
    fn uninstall_success_requires_completion_and_removed_executables() {
        let directory = std::env::temp_dir()
            .join(format!("axolotl-uninstall-result-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let status = directory.join("uninstall.status");
        assert!(uninstall_result(0, &status, &directory).is_err());
        fs::write(&status, "82").unwrap();
        assert!(uninstall_result(0, &status, &directory).is_err());
        fs::write(&status, "error:Could not remove a locked file").unwrap();
        assert!(
            uninstall_result(2, &status, &directory)
                .unwrap_err()
                .message
                .contains("locked file")
        );
        fs::write(&status, "100").unwrap();
        assert!(uninstall_result(2, &status, &directory).is_err());
        for filename in [MAIN_BINARY_NAME, "uninstall.exe"] {
            let file = directory.join(filename);
            fs::write(&file, "still installed").unwrap();
            assert!(uninstall_result(0, &status, &directory).is_err());
            fs::remove_file(file).unwrap();
        }
        assert!(uninstall_result(0, &status, &directory).is_ok());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn uninstall_preserves_unicode_failure_paths() {
        let directory = std::env::temp_dir()
            .join(format!("axolotl-uninstall-unicode-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let status = directory.join("uninstall.status");
        let message = r"error:Could not remove: D:\游戏\启动器.exe";
        let bytes: Vec<u8> = [0xfeff_u16]
            .into_iter()
            .chain(message.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        fs::write(&status, bytes).unwrap();
        assert_eq!(
            uninstall_result(2, &status, &directory)
                .unwrap_err()
                .message,
            &message[6..]
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn uac_cancellation_and_access_denied_keep_the_windows_error_codes() {
        for code in [1223, 5] {
            let error = windows::core::Error::from_hresult(
                windows::core::HRESULT::from_win32(code),
            );
            assert_eq!(
                super::windows_error(error).raw_os_error(),
                Some(code as i32)
            );
        }
    }

    #[test]
    fn writable_install_directory_does_not_require_elevation() {
        let directory = std::env::temp_dir().join(format!(
            "axolotl-installer-ui-elevation-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory)
            .expect("test directory should be created");

        assert!(!install_dir_requires_elevation(
            &directory.join("Axolotl Launcher")
        ));

        fs::remove_dir_all(directory)
            .expect("test directory should be removed");
    }

    #[test]
    fn wide_strings_preserve_windows_paths_and_end_with_null() {
        let value = wide_null(r"C:\Downloads\Axolotl Launcher Setup.exe");

        assert_eq!(value.last(), Some(&0));
        assert_eq!(
            String::from_utf16(&value[..value.len() - 1])
                .expect("test path should be valid UTF-16"),
            r"C:\Downloads\Axolotl Launcher Setup.exe"
        );
    }

    #[test]
    fn launching_from_missing_install_directory_reports_error() {
        let missing = std::env::temp_dir().join(format!(
            "axolotl-installer-ui-missing-{}",
            std::process::id()
        ));
        assert!(!missing.exists());

        assert!(launch_main_process(&missing).is_err());
    }
}
