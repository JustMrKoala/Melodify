//! Windows desktop integration: the tray icon, starting with Windows and the
//! glass title bar.

use crossbeam_channel::{unbounded, Receiver};
use eframe::egui;

/// Command line flag used by the autostart entry: start hidden in the tray.
pub const TRAY_FLAG: &str = "--tray";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrayCmd {
    Show,
    PlayPause,
    Next,
    Prev,
    Quit,
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, IsIconic, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, GWL_EXSTYLE, SW_HIDE,
        SW_RESTORE, SW_SHOW, SW_SHOWNA, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    pub fn hwnd(raw: isize) -> HWND {
        raw as HWND
    }

    fn set_tool_window(h: HWND, on: bool) {
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            let ex = if on { (ex | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW } else { ex & !WS_EX_TOOLWINDOW };
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex as isize);
        }
    }

    /// "Hides" the window while Windows still treats it as shown: cloaked
    /// (invisible), without a taskbar button and out of Alt+Tab. A truly
    /// hidden window gets no paint messages, which stalls eframe's loop.
    pub fn hide_to_tray(raw: isize) {
        let h = hwnd(raw);
        cloak(raw, true);
        unsafe {
            // hiding hands the focus to the next window
            ShowWindow(h, SW_HIDE);
            set_tool_window(h, true);
            ShowWindow(h, SW_SHOWNA);
        }
    }

    pub fn show(raw: isize) {
        let h = hwnd(raw);
        unsafe {
            ShowWindow(h, SW_HIDE);
            set_tool_window(h, false);
            cloak(raw, false);
            ShowWindow(h, SW_SHOW);
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
        }
    }

    fn set_attr(raw: isize, attr: u32, value: u32) -> bool {
        unsafe {
            DwmSetWindowAttribute(hwnd(raw), attr, &value as *const u32 as *const _, std::mem::size_of::<u32>() as u32) == 0
        }
    }

    /// A cloaked window is fully invisible even while Windows thinks it is
    /// shown.
    pub fn cloak(raw: isize, on: bool) {
        const DWMWA_CLOAK: u32 = 13;
        set_attr(raw, DWMWA_CLOAK, on as u32);
    }

    /// Dark title bar with a frosted glass (acrylic) backdrop and rounded
    /// corners. Each attribute is ignored on Windows versions without it.
    pub fn glass(raw: isize) {
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWA_BORDER_COLOR: u32 = 34;
        const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
        const DWMSBT_TRANSIENTWINDOW: u32 = 3; // acrylic
        const DWMWCP_ROUND: u32 = 2;
        set_attr(raw, DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
        set_attr(raw, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
        // a hairline border in the app's own border colour (0x00BBGGRR)
        set_attr(raw, DWMWA_BORDER_COLOR, 0x0032_2828);
        set_attr(raw, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW);
    }
}

pub fn show_window(hwnd: Option<isize>) {
    #[cfg(windows)]
    if let Some(h) = hwnd {
        win::show(h);
    }
}

pub fn hide_to_tray(hwnd: Option<isize>) {
    #[cfg(windows)]
    if let Some(h) = hwnd {
        win::hide_to_tray(h);
    }
}

pub fn cloak_window(hwnd: Option<isize>, on: bool) {
    #[cfg(windows)]
    if let Some(h) = hwnd {
        win::cloak(h, on);
    }
}

pub fn apply_glass(hwnd: Option<isize>) {
    #[cfg(windows)]
    if let Some(h) = hwnd {
        win::glass(h);
    }
}

// ---------------------------------------------------------------------------
// Tray icon
// ---------------------------------------------------------------------------

pub struct Tray {
    #[cfg(windows)]
    icon: tray_icon::TrayIcon,
    #[cfg(windows)]
    play_item: tray_icon::menu::MenuItem,
    pub rx: Receiver<TrayCmd>,
    last_tip: String,
    last_playing: Option<bool>,
}

impl Tray {
    /// Creates the tray icon. Must run on the UI thread, which owns the
    /// Windows message loop the icon talks through.
    #[cfg(windows)]
    pub fn new(hwnd: Option<isize>, ctx: egui::Context) -> Option<Self> {
        use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
        use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

        let img = image::load_from_memory(include_bytes!("../assets/logo_128.png")).ok()?;
        let img = img.resize_exact(32, 32, image::imageops::FilterType::Lanczos3).to_rgba8();
        let icon = tray_icon::Icon::from_rgba(img.into_raw(), 32, 32).ok()?;

        let show = MenuItem::new("Show Melodify", true, None);
        let play = MenuItem::new("Play", true, None);
        let next = MenuItem::new("Next", true, None);
        let prev = MenuItem::new("Previous", true, None);
        let quit = MenuItem::new("Quit Melodify", true, None);
        let menu = Menu::new();
        menu.append_items(&[
            &show,
            &PredefinedMenuItem::separator(),
            &play,
            &next,
            &prev,
            &PredefinedMenuItem::separator(),
            &quit,
        ])
        .ok()?;

        let ids = [
            (show.id().clone(), TrayCmd::Show),
            (play.id().clone(), TrayCmd::PlayPause),
            (next.id().clone(), TrayCmd::Next),
            (prev.id().clone(), TrayCmd::Prev),
            (quit.id().clone(), TrayCmd::Quit),
        ];
        let (tx, rx) = unbounded();

        // These handlers run inside the Windows message loop. Showing the
        // window right here makes it appear without waiting for a frame.
        let tx2 = tx.clone();
        let ctx2 = ctx.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            if let Some((_, cmd)) = ids.iter().find(|(id, _)| *id == e.id) {
                if *cmd == TrayCmd::Show {
                    show_window(hwnd);
                }
                let _ = tx2.send(*cmd);
                ctx2.request_repaint();
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_window(hwnd);
                let _ = tx.send(TrayCmd::Show);
                ctx.request_repaint();
            }
        }));

        let icon = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip("Melodify")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .ok()?;
        Some(Self { icon, play_item: play, rx, last_tip: String::new(), last_playing: None })
    }

    #[cfg(not(windows))]
    pub fn new(_hwnd: Option<isize>, _ctx: egui::Context) -> Option<Self> {
        None
    }

    /// Keeps the tooltip and the play item in step with the player.
    pub fn update(&mut self, song: Option<(&str, &str)>, playing: bool) {
        let tip = match song {
            Some((t, a)) => {
                let s = format!("{t}\n{a}");
                // Windows cuts tooltips at 127 characters
                s.chars().take(120).collect()
            }
            None => "Melodify".to_string(),
        };
        if tip != self.last_tip {
            #[cfg(windows)]
            let _ = self.icon.set_tooltip(Some(&tip));
            self.last_tip = tip;
        }
        if self.last_playing != Some(playing) {
            #[cfg(windows)]
            self.play_item.set_text(if playing { "Pause" } else { "Play" });
            self.last_playing = Some(playing);
        }
    }
}

// ---------------------------------------------------------------------------
// Start with Windows
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod autostart {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
    };

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "Melodify";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn open(access: u32) -> Option<HKEY> {
        let mut key: HKEY = std::ptr::null_mut();
        let ok = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), 0, access, &mut key) };
        (ok == ERROR_SUCCESS).then_some(key)
    }

    pub fn command() -> Option<String> {
        let exe = std::env::current_exe().ok()?;
        Some(format!("\"{}\" {}", exe.display(), super::TRAY_FLAG))
    }

    /// The command currently registered, if any.
    pub fn registered() -> Option<String> {
        let key = open(KEY_QUERY_VALUE)?;
        let name = wide(NAME);
        let mut buf = vec![0u16; 2048];
        let mut len = (buf.len() * 2) as u32;
        let ok = unsafe {
            RegQueryValueExW(key, name.as_ptr(), std::ptr::null(), std::ptr::null_mut(), buf.as_mut_ptr() as *mut u8, &mut len)
        };
        unsafe { RegCloseKey(key) };
        if ok != ERROR_SUCCESS {
            return None;
        }
        let n = (len as usize / 2).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]).trim_end_matches('\0').to_string())
    }

    pub fn set(on: bool) -> Result<(), String> {
        let key = open(KEY_SET_VALUE).ok_or("Could not open the Windows startup list")?;
        let name = wide(NAME);
        let ok = if on {
            let cmd = wide(&command().ok_or("Could not find Melodify.exe")?);
            unsafe { RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, cmd.as_ptr() as *const u8, (cmd.len() * 2) as u32) }
        } else {
            let r = unsafe { RegDeleteValueW(key, name.as_ptr()) };
            // already absent is fine
            if r == 2 {
                ERROR_SUCCESS
            } else {
                r
            }
        };
        unsafe { RegCloseKey(key) };
        if ok == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("Windows refused the change (error {ok})"))
        }
    }
}

/// Whether Melodify starts with Windows.
pub fn autostart_enabled() -> bool {
    #[cfg(windows)]
    return autostart::registered().is_some();
    #[cfg(not(windows))]
    false
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    #[cfg(windows)]
    return autostart::set(on);
    #[cfg(not(windows))]
    {
        let _ = on;
        Err("Only supported on Windows".into())
    }
}

/// If the exe moved since autostart was turned on, point the entry at the
/// current exe so startup keeps working.
pub fn refresh_autostart() {
    #[cfg(windows)]
    if let (Some(reg), Some(cmd)) = (autostart::registered(), autostart::command()) {
        // a development build must not take over the entry
        let dev = std::env::current_exe().is_ok_and(|p| p.components().any(|c| c.as_os_str() == "target"));
        if !dev && !reg.eq_ignore_ascii_case(&cmd) {
            let _ = autostart::set(true);
        }
    }
}

/// True when started by the autostart entry.
pub fn started_in_tray() -> bool {
    std::env::args().any(|a| a == TRAY_FLAG)
}

// ---------------------------------------------------------------------------
// Single instance: starting Melodify again opens the running one
// ---------------------------------------------------------------------------

#[cfg(windows)]
static SHOW_EVENT: std::sync::OnceLock<isize> = std::sync::OnceLock::new();

/// Returns false when Melodify is already running. In that case the running
/// copy has been asked to show its window, unless this start came from the
/// Windows startup list.
pub fn claim_single_instance() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};
        use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
        let name: Vec<u16> = r"Local\Melodify.Show".encode_utf16().chain(std::iter::once(0)).collect();
        let h = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
        if h.is_null() {
            return true;
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            if !started_in_tray() {
                unsafe {
                    // let the running copy take the foreground
                    AllowSetForegroundWindow(ASFW_ANY);
                    SetEvent(h);
                }
            }
            return false;
        }
        let _ = SHOW_EVENT.set(h as isize);
    }
    true
}

/// Shows the window when a second start asks for it.
pub fn listen_for_show(hwnd: Option<isize>, ctx: egui::Context) -> Receiver<()> {
    let (tx, rx) = unbounded();
    #[cfg(windows)]
    if let Some(&h) = SHOW_EVENT.get() {
        use windows_sys::Win32::System::Threading::{WaitForSingleObject, INFINITE};
        let _ = std::thread::Builder::new().name("single-instance".into()).spawn(move || loop {
            if unsafe { WaitForSingleObject(h as _, INFINITE) } != 0 {
                return;
            }
            show_window(hwnd);
            if tx.send(()).is_err() {
                return;
            }
            ctx.request_repaint();
        });
    }
    #[cfg(not(windows))]
    let _ = (hwnd, ctx, tx);
    rx
}
