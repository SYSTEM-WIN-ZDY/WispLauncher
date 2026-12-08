// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Native Windows installer UI built with native-windows-gui.
//!
//! Uses real Win32 controls (no WebView2 runtime required) and a `Notice`
//! object to receive progress from the installer worker thread.

#![cfg(windows)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use native_windows_derive as nwd;
use native_windows_gui as nwg;
use nwd::NwgUi;
use nwg::NativeUi;
use windows::Win32::{
    Foundation::COLORREF,
    Graphics::Gdi::{
        BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect,
        PAINTSTRUCT, SetBkMode, SetTextColor, TRANSPARENT,
    },
    UI::{
        Controls::PBM_SETBARCOLOR,
        WindowsAndMessaging::{
            SendMessageW, WM_CTLCOLORBTN, WM_CTLCOLORSTATIC,
        },
    },
};

/// Wisp blue accent, matching the launcher's brand color.
const ACCENT: COLORREF = COLORREF(0x00_EB_A5_00); // BGR: #00A5EB
const SURFACE: COLORREF = COLORREF(0x00_18_16_14); // BGR: #141618
const TEXT: COLORREF = COLORREF(0x00_FA_FA_FA); // #FAFAFA

const LOGO_PNG: &[u8] = include_bytes!("../../app/icons/128x128.png");

use crate::windows::{
    Arguments, InstallFailure, InstallRequest, Language, UninstallRequest,
    launch_main_process, start_install, start_uninstall, validate_request,
};

#[derive(Default)]
pub(crate) struct SharedState {
    pub(crate) progress: u8,
    pub(crate) message: String,
    pub(crate) finished: Option<Result<(), InstallFailure>>,
}

pub(crate) type Shared = Arc<Mutex<SharedState>>;

#[derive(Default, NwgUi)]
pub struct InstallerUi {
    #[nwg_control(size: (940, 620), center: true, title: "WispLauncher Setup", flags: "WINDOW|VISIBLE|MINIMIZE_BOX")]
    #[nwg_events(OnWindowClose: [InstallerUi::on_close])]
    window: nwg::Window,

    /// Blue accent bar running across the top of the window.
    #[nwg_control(parent: window, position: (0, 0), size: (940, 6), flags: "VISIBLE")]
    accent_bar: nwg::Frame,

    #[nwg_control(parent: window, position: (48, 36), size: (72, 72))]
    logo: nwg::ImageFrame,
    /// Keeps the logo bitmap alive for the lifetime of the image frame.
    logo_bitmap: Rc<RefCell<Option<nwg::Bitmap>>>,
    /// Owns the larger heading font used for titles.
    heading_font: Rc<RefCell<Option<nwg::Font>>>,

    #[nwg_control(parent: window, text: "WispLauncher", position: (136, 48), size: (400, 44))]
    title: nwg::Label,

    // Welcome screen
    #[nwg_control(parent: window, text: "Install WispLauncher", position: (48, 140), size: (844, 40))]
    welcome_title: nwg::Label,
    #[nwg_control(parent: window, text: "This wizard will install WispLauncher on your computer.", position: (48, 190), size: (844, 60))]
    welcome_copy: nwg::Label,
    #[nwg_control(parent: window, text: "Install", position: (672, 510), size: (220, 44))]
    #[nwg_events(OnButtonClick: [InstallerUi::on_welcome_next])]
    welcome_next: nwg::Button,

    // Configure screen
    #[nwg_control(parent: window, text: "Choose installation locations", position: (48, 100), size: (844, 40))]
    configure_title: nwg::Label,
    #[nwg_control(parent: window, text: "Install folder", position: (48, 160), size: (240, 24))]
    install_dir_label: nwg::Label,
    #[nwg_control(parent: window, text: "", position: (300, 156), size: (480, 26), flags: "VISIBLE|TAB_STOP")]
    install_dir: nwg::TextInput,
    #[nwg_control(parent: window, text: "Browse...", position: (792, 156), size: (100, 26))]
    #[nwg_events(OnButtonClick: [InstallerUi::on_browse_install])]
    browse_install: nwg::Button,
    #[nwg_control(parent: window, text: "Application data", position: (48, 210), size: (240, 24))]
    resource_dir_label: nwg::Label,
    #[nwg_control(parent: window, text: "", position: (300, 206), size: (480, 26), flags: "VISIBLE|TAB_STOP")]
    resource_dir: nwg::TextInput,
    #[nwg_control(parent: window, text: "Browse...", position: (792, 206), size: (100, 26))]
    #[nwg_events(OnButtonClick: [InstallerUi::on_browse_resource])]
    browse_resource: nwg::Button,
    #[nwg_control(parent: window, text: "Create a desktop shortcut", position: (48, 270), size: (500, 24), flags: "VISIBLE|TAB_STOP")]
    desktop_shortcut: nwg::CheckBox,
    #[nwg_control(parent: window, text: "Associate Minecraft files", position: (48, 304), size: (500, 24), flags: "VISIBLE|TAB_STOP")]
    file_association: nwg::CheckBox,
    #[nwg_control(parent: window, text: "Associate schematic files", position: (48, 338), size: (500, 24), flags: "VISIBLE|TAB_STOP")]
    schematic_association: nwg::CheckBox,
    #[nwg_control(parent: window, text: "Launch after install", position: (48, 372), size: (500, 24), flags: "VISIBLE|TAB_STOP")]
    launch_after: nwg::CheckBox,
    #[nwg_control(parent: window, text: "Also delete application data", position: (48, 270), size: (500, 24), flags: "VISIBLE|TAB_STOP")]
    delete_app_data: nwg::CheckBox,
    #[nwg_control(parent: window, text: "", position: (48, 430), size: (844, 40))]
    validation_error: nwg::Label,
    #[nwg_control(parent: window, text: "Install", position: (492, 510), size: (180, 44))]
    #[nwg_events(OnButtonClick: [InstallerUi::on_configure_next])]
    configure_next: nwg::Button,
    #[nwg_control(parent: window, text: "Cancel", position: (684, 510), size: (160, 44))]
    #[nwg_events(OnButtonClick: [InstallerUi::on_cancel])]
    configure_cancel: nwg::Button,

    // Progress screen
    #[nwg_control(parent: window, text: "Installing", position: (48, 130), size: (600, 40))]
    progress_title: nwg::Label,
    #[nwg_control(parent: window, position: (48, 190), size: (844, 24))]
    progress_bar: nwg::ProgressBar,
    #[nwg_control(parent: window, text: "0%", position: (780, 146), size: (112, 32))]
    progress_value: nwg::Label,
    #[nwg_control(parent: window, text: "Preparing...", position: (48, 240), size: (844, 40))]
    progress_status: nwg::Label,
    #[nwg_control(parent: window, text: "", position: (48, 300), size: (844, 100))]
    progress_error: nwg::Label,
    #[nwg_control(parent: window, text: "Cancel", position: (684, 510), size: (160, 44))]
    #[nwg_events(OnButtonClick: [InstallerUi::on_cancel])]
    progress_cancel: nwg::Button,

    // Complete screen
    #[nwg_control(parent: window, text: "Installation complete", position: (48, 180), size: (844, 48))]
    complete_title: nwg::Label,
    #[nwg_control(parent: window, text: "", position: (48, 250), size: (844, 100))]
    complete_error: nwg::Label,
    #[nwg_control(parent: window, text: "Finish", position: (684, 510), size: (160, 44))]
    #[nwg_events(OnButtonClick: [InstallerUi::on_finish])]
    complete_finish: nwg::Button,

    #[nwg_control(parent: window)]
    #[nwg_events(OnNotice: [InstallerUi::on_notice])]
    notice: nwg::Notice,

    /// Drives the eased progress bar animation.
    #[nwg_control(parent: window, interval: Duration::from_millis(16))]
    #[nwg_events(OnTimerTick: [InstallerUi::on_timer_tick])]
    animation_timer: nwg::AnimationTimer,

    // Runtime state
    args: Option<Arguments>,
    shared: Shared,
    uninstall: bool,
    installing: Cell<bool>,
    launch_after_install: Cell<bool>,
    /// Progress target reported by the installer thread.
    target_progress: Cell<u32>,
    /// Currently displayed progress (eased towards target each tick).
    shown_progress: Cell<u32>,
    /// Raw event handler providing the dark surface and blue accents.
    raw_handler: Rc<RefCell<Option<nwg::RawEventHandler>>>,
}

impl InstallerUi {
    fn set_screen(&self, screen: Screen) {
        let welcome = screen == Screen::Welcome;
        let configure = screen == Screen::Configure;
        let progress = screen == Screen::Progress;
        let complete = screen == Screen::Complete;
        self.welcome_title.set_visible(welcome);
        self.welcome_copy.set_visible(welcome);
        self.welcome_next.set_visible(welcome);
        self.configure_title.set_visible(configure);
        self.install_dir_label.set_visible(configure);
        self.install_dir.set_visible(configure);
        self.browse_install.set_visible(configure);
        self.resource_dir_label.set_visible(configure);
        self.resource_dir.set_visible(configure);
        self.browse_resource.set_visible(configure);
        self.desktop_shortcut
            .set_visible(configure && !self.uninstall);
        self.file_association
            .set_visible(configure && !self.uninstall);
        self.schematic_association
            .set_visible(configure && !self.uninstall);
        self.launch_after.set_visible(configure && !self.uninstall);
        self.delete_app_data
            .set_visible(configure && self.uninstall);
        self.validation_error.set_visible(configure);
        self.configure_next.set_visible(configure);
        self.configure_cancel.set_visible(configure);
        self.progress_title.set_visible(progress);
        self.progress_bar.set_visible(progress);
        self.progress_value.set_visible(progress);
        self.progress_status.set_visible(progress);
        self.progress_error.set_visible(progress);
        self.progress_cancel.set_visible(progress);
        self.complete_title.set_visible(complete);
        self.complete_error.set_visible(complete);
        self.complete_finish.set_visible(complete);
    }

    fn on_welcome_next(&self) {
        self.set_screen(Screen::Configure);
    }

    fn on_browse_install(&self) {
        let current = self.install_dir.text();
        if let Some(path) =
            pick_folder("Select the program installation location", &current)
        {
            self.install_dir.set_text(&path);
        }
    }

    fn on_browse_resource(&self) {
        let current = self.resource_dir.text();
        if let Some(path) =
            pick_folder("Select the application directory", &current)
        {
            self.resource_dir.set_text(&path);
        }
    }

    fn on_configure_next(&self) {
        let Some(args) = &self.args else { return };
        if self.uninstall {
            let request = UninstallRequest {
                delete_app_data: self.delete_app_data.check_state()
                    == nwg::CheckBoxState::Checked,
            };
            self.installing.set(true);
            self.set_screen(Screen::Progress);
            let sender = self.notice.sender();
            let shared = self.shared.clone();
            let installer = args.installer.clone();
            let dir = args.bootstrap.install_dir.clone();
            let uninstall = args.bootstrap.uninstall;
            std::thread::spawn(move || {
                start_uninstall(
                    installer,
                    std::path::PathBuf::from(dir),
                    request,
                    sender,
                    shared,
                    uninstall,
                );
            });
        } else {
            let request = InstallRequest {
                install_dir: self.install_dir.text(),
                resource_dir: self.resource_dir.text(),
                desktop_shortcut: self.desktop_shortcut.check_state()
                    == nwg::CheckBoxState::Checked,
                file_association: self.file_association.check_state()
                    == nwg::CheckBoxState::Checked,
                schematic_file_association: self
                    .schematic_association
                    .check_state()
                    == nwg::CheckBoxState::Checked,
                launch_after: self.launch_after.check_state()
                    == nwg::CheckBoxState::Checked,
            };
            if let Err((field, _code)) =
                validate_request(&request, args.bootstrap.fresh_install)
            {
                self.validation_error.set_text(&format!("Invalid {field}"));
                return;
            }
            self.installing.set(true);
            self.launch_after_install.set(request.launch_after);
            self.set_screen(Screen::Progress);
            let sender = self.notice.sender();
            let shared = self.shared.clone();
            let installer = args.installer.clone();
            std::thread::spawn(move || {
                start_install(installer, request, sender, shared);
            });
        }
    }

    fn on_notice(&self) {
        let state =
            self.shared.lock().expect("shared installer state poisoned");
        if state.progress > 0 {
            // Let the timer ease the bar towards the reported value instead
            // of jumping, which reads as a smooth, continuous install.
            self.target_progress.set(state.progress as u32);
            if self.shown_progress.get() == 0 {
                self.progress_bar.set_pos(2);
                self.shown_progress.set(2);
            }
            self.animation_timer.start();
        }
        if !state.message.is_empty() {
            self.progress_status.set_text(&state.message);
        }
        if let Some(result) = &state.finished {
            self.installing.set(false);
            match result {
                Ok(()) => {
                    self.set_screen(Screen::Complete);
                }
                Err(error) => {
                    self.progress_error.set_text(&error.message);
                    self.complete_error.set_text(&error.message);
                }
            }
        }
    }

    /// Eases the displayed progress towards the target: fast when far away,
    /// slowing as it converges so the bar never stalls visibly at a jump.
    fn on_timer_tick(&self) {
        let target = self.target_progress.get();
        let shown = self.shown_progress.get();
        if shown >= target {
            if self.shown_progress.get() != target {
                self.shown_progress.set(target);
                self.progress_bar.set_pos(target);
                self.progress_value.set_text(&format!("{target}%"));
            }
            self.animation_timer.stop();
            return;
        }
        let step = ((target - shown + 3) / 4).max(1);
        let next = (shown + step).min(target);
        self.shown_progress.set(next);
        self.progress_bar.set_pos(next);
        self.progress_value.set_text(&format!("{next}%"));
    }

    fn on_cancel(&self) {
        if !self.installing.get() {
            nwg::stop_thread_dispatch();
        }
    }

    fn on_finish(&self) {
        if self.launch_after_install.get()
            && !self.uninstall
            && let Some(args) = &self.args
        {
            let install_dir =
                std::path::PathBuf::from(&args.bootstrap.install_dir);
            if let Err(error) = launch_main_process(&install_dir) {
                self.complete_error.set_text(&error);
                return;
            }
        }
        nwg::stop_thread_dispatch();
    }

    fn on_close(&self) {
        if !self.installing.get() {
            nwg::stop_thread_dispatch();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Welcome,
    Configure,
    Progress,
    Complete,
}

fn pick_folder(title: &str, current: &str) -> Option<String> {
    let mut dialog: nwg::FileDialog = Default::default();
    nwg::FileDialog::builder()
        .title(title)
        .action(nwg::FileDialogAction::OpenDirectory)
        .default_folder(current)
        .build(&mut dialog)
        .ok()?;
    if dialog.run::<nwg::ControlHandle>(None) {
        dialog
            .get_selected_item()
            .ok()
            .map(|item| item.to_string_lossy().into_owned())
    } else {
        None
    }
}

pub(crate) fn run(args: Arguments) -> Result<(), String> {
    nwg::init()
        .map_err(|error| format!("initializing native UI failed: {error}"))?;
    nwg::Font::set_global_family("Segoe UI")
        .map_err(|error| format!("setting global font failed: {error}"))?;

    let uninstall = args.bootstrap.uninstall;
    let zh = matches!(args.bootstrap.language, Language::ZhCn);
    let shared: Shared = Arc::new(Mutex::new(SharedState::default()));
    let ui = InstallerUi::build_ui(InstallerUi {
        args: Some(args),
        shared,
        uninstall,
        installing: Cell::new(false),
        launch_after_install: Cell::new(false),
        target_progress: Cell::new(0),
        shown_progress: Cell::new(0),
        logo_bitmap: Rc::new(RefCell::new(None)),
        raw_handler: Rc::new(RefCell::new(None)),
        heading_font: Rc::new(RefCell::new(None)),
        ..Default::default()
    })
    .map_err(|error| format!("building installer UI failed: {error}"))?;

    // Emphasise the product name and screen headings with larger type.
    let mut heading_font: Option<nwg::Font> = None;
    let mut font = nwg::Font::default();
    if nwg::Font::builder()
        .family("Segoe UI Semibold")
        .size(24)
        .build(&mut font)
        .is_ok()
    {
        ui.title.set_font(Some(&font));
        ui.welcome_title.set_font(Some(&font));
        ui.configure_title.set_font(Some(&font));
        ui.progress_title.set_font(Some(&font));
        ui.complete_title.set_font(Some(&font));
        heading_font = Some(font);
    }
    // Own the font so it outlives the controls that reference it.
    *ui.heading_font.borrow_mut() = heading_font;

    // Brand logo rendered with a real Win32 image control.
    let mut logo_bitmap = nwg::Bitmap::from_bin(LOGO_PNG)
        .map_err(|error| format!("loading installer logo failed: {error}"))?;
    ui.logo.set_bitmap(Some(&mut logo_bitmap));
    *ui.logo_bitmap.borrow_mut() = Some(logo_bitmap);

    // Wisp brand blue for the install progress indicator.
    unsafe {
        let _ = SendMessageW(
            windows::Win32::Foundation::HWND(
                ui.progress_bar.handle.hwnd().unwrap_or_default() as isize
                    as *mut core::ffi::c_void,
            ),
            PBM_SETBARCOLOR,
            Some(windows::Win32::Foundation::WPARAM(0)),
            Some(windows::Win32::Foundation::LPARAM(ACCENT.0 as isize)),
        );
    }

    // Dark surface with blue accent details. The raw handler keeps the
    // native controls (and their accessibility behaviour) while recoloring
    // the parts that would otherwise use the light system palette.
    let surface = unsafe { CreateSolidBrush(SURFACE) };
    *ui.raw_handler.borrow_mut() = Some(
        nwg::bind_raw_event_handler(
            &ui.window.handle,
            0x9000,
            move |hwnd, msg, wparam, _lparam| {
                match msg {
                    WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                        unsafe {
                            let hdc = windows::Win32::Graphics::Gdi::HDC(
                                wparam as *mut core::ffi::c_void,
                            );
                            let _ = SetBkMode(hdc, TRANSPARENT);
                            let _ = SetTextColor(hdc, TEXT);
                        }
                        // nwg's raw handler expects winapi's LRESULT (isize).
                        Some(surface.0 as isize)
                    }
                    0x000F => {
                        // WM_PAINT: draw the blue brand bar across the top.
                        unsafe {
                            let hwnd = windows::Win32::Foundation::HWND(
                                hwnd as isize as *mut core::ffi::c_void,
                            );
                            let mut paint = PAINTSTRUCT::default();
                            let hdc = BeginPaint(hwnd, &raw mut paint);
                            if !hdc.0.is_null() {
                                let bar = CreateSolidBrush(ACCENT);
                                let rect = windows::Win32::Foundation::RECT {
                                    left: 0,
                                    top: 0,
                                    right: 940,
                                    bottom: 6,
                                };
                                let _ = FillRect(hdc, &raw const rect, bar);
                                let _ = DeleteObject(
                                    windows::Win32::Graphics::Gdi::HGDIOBJ(
                                        bar.0,
                                    ),
                                );
                                let _ = EndPaint(hwnd, &raw const paint);
                            }
                        }
                        None
                    }
                    _ => None,
                }
            },
        )
        .map_err(|error| format!("installing theme handler failed: {error}"))?,
    );

    if zh {
        ui.welcome_title.set_text("安装 WispLauncher");
        ui.welcome_copy
            .set_text("此向导将在你的电脑上安装 WispLauncher。");
        ui.configure_title.set_text("选择安装位置");
        ui.welcome_next.set_text("安装");
        ui.configure_next.set_text("下一步");
        ui.progress_title.set_text("正在安装");
        ui.complete_title.set_text("安装完成");
        ui.complete_finish.set_text("完成");
    }

    if let Some(args) = &ui.args {
        ui.install_dir.set_text(&args.bootstrap.install_dir);
        ui.resource_dir.set_text(&args.bootstrap.resource_dir);
        ui.file_association.set_check_state(
            if args.bootstrap.file_association {
                nwg::CheckBoxState::Checked
            } else {
                nwg::CheckBoxState::Unchecked
            },
        );
        ui.schematic_association.set_check_state(
            if args.bootstrap.schematic_file_association {
                nwg::CheckBoxState::Checked
            } else {
                nwg::CheckBoxState::Unchecked
            },
        );
    }

    ui.set_screen(Screen::Welcome);
    nwg::dispatch_thread_events();
    Ok(())
}
