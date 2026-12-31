//! Checks saved window positions before restoring them.
//!
//! eframe already places the window on-screen. The session can still refer
//! to a monitor that was unplugged, so check before moving the window there.

/// Why a Wayland window cannot be kept above others from the app, and what
/// to do instead.
pub fn on_top_unavailable(locale: crate::i18n::Locale) -> std::borrow::Cow<'static, str> {
    use crate::i18n::gettext;
    gettext(
        locale,
        "On Wayland, use your desktop's Keep Above shortcut or window rule.",
    )
}

/// The download guide, which documents the OpenGL 2.0 requirement and is
/// the help page the no-window dialog offers.
pub const DOWNLOAD_PAGE: &str = "https://spotifast.rocks/download/";

/// The dialog fastframe-graphics shows when no window could open, in the
/// interface language: Windows on ARM is pointed at Microsoft's
/// compatibility pack, where its OpenGL comes from; anything else at the
/// graphics driver and the download guide.
pub fn no_window_dialog(
    locale: crate::i18n::Locale,
    trouble: &fastframe_graphics::Trouble<'_>,
) -> fastframe_graphics::Dialog {
    use crate::i18n::gettext;
    let english = fastframe_graphics::Dialog::english(trouble);
    fastframe_graphics::Dialog {
        title: gettext(locale, "Spotifast cannot open its window").into_owned(),
        body: no_window_body(locale, trouble.cause, trouble.help_url)
            .unwrap_or_else(|| english.body.clone()),
        open_label: gettext(locale, "Open page").into_owned(),
        close_label: gettext(locale, "Close").into_owned(),
        ..english
    }
}

/// The dialog's explanation for `cause`, or `None` for a cause fastframe
/// added later, which keeps fastframe's English.
fn no_window_body(
    locale: crate::i18n::Locale,
    cause: fastframe_graphics::Cause,
    help_url: Option<&str>,
) -> Option<String> {
    use crate::i18n::gettext;
    Some(match cause {
        fastframe_graphics::Cause::WindowsOnArm => gettext(
            locale,
            "On Windows on ARM, the OpenGL that Spotifast draws with comes from Microsoft's OpenCL, OpenGL & Vulkan Compatibility Pack. Open its Microsoft Store page to install or repair it?",
        )
        .into_owned(),
        fastframe_graphics::Cause::NoGraphicsDriver => gettext(
            locale,
            // Translators: Keep {url} exactly as written. It becomes the address
            // of the Spotifast download page.
            "Spotifast needs a graphics driver with OpenGL 2.0 or newer, and this PC or virtual machine does not provide one. Install the graphics driver, or turn on GPU acceleration for the virtual machine. Open {url} to read more?",
        )
        .replace("{url}", help_url.unwrap_or(DOWNLOAD_PAGE)),
        _ => return None,
    })
}

/// Minimize the active window without leaving egui's macOS viewport flag stale
/// when the user later restores it from the Dock.
pub fn minimize_window(ctx: &egui::Context) {
    #[cfg(target_os = "macos")]
    {
        use objc2::{MainThreadMarker, sel};
        use objc2_app_kit::NSApplication;
        use objc2_foundation::NSObjectNSDelayedPerforming;

        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(mtm);
        let window = app.currentEvent().and_then(|event| event.window(mtm));
        if let Some(window) = window.or_else(|| app.keyWindow()) {
            // Let egui finish this frame before AppKit minimizes the window.
            // SAFETY: NSWindow's selector takes one optional sender argument.
            unsafe {
                window.performSelector_withObject_afterDelay(sel!(miniaturize:), None, 0.0);
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    #[cfg(target_os = "macos")]
    let _ = ctx;
}

/// Keep the drop shadow of a window without decorations out of full screen
/// on Windows. Call it every frame with whether the window is undecorated.
///
/// winit makes that shadow by leaving the window's top pixel row out of its
/// client area. egui-winit turns the shadow off for a window created in full
/// screen, but not for one that enters it later, so full screen kept a strip
/// along the top of the screen the app never paints: white, or whatever the
/// window last showed there. egui-winit decides the shadow again on every
/// Decorations command, so one goes out each time full screen starts or ends.
pub fn keep_shadow_out_of_fullscreen(ctx: &egui::Context, undecorated: bool) {
    #[cfg(windows)]
    {
        let Some(fullscreen) = ctx.input(|input| input.viewport().fullscreen) else {
            return;
        };
        let id = egui::Id::unique("window-fullscreen-shadow");
        let before = ctx.data(|data| data.get_temp::<bool>(id));
        if before == Some(fullscreen) {
            return;
        }
        ctx.data_mut(|data| data.insert_temp(id, fullscreen));
        // The first frame only records: egui-winit chose the shadow for the
        // mode the window was created in.
        if before.is_some() && undecorated {
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        }
    }
    #[cfg(not(windows))]
    let _ = (ctx, undecorated);
}

/// Leave drawing the window's frame to the Windows compositor at all times.
///
/// By default Windows decides that from the window's style. Full screen
/// takes the caption away, so the compositor hands the frame back to the
/// window, and takes it over again a moment after full screen ends. In
/// between, the window's default handling paints the frame itself: the old
/// caption with its buttons and a white border, over the app's own title
/// bar, until the next frame is drawn (#1345). With the policy fixed the
/// frame never changes hands. The shadow of a window without decorations
/// comes from the compositor's frame and stays as it was.
#[cfg(windows)]
pub fn keep_frame_with_compositor(hwnd: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{
        DWMNCRP_ENABLED, DWMWA_NCRENDERING_POLICY, DwmSetWindowAttribute,
    };
    let policy = DWMNCRP_ENABLED;
    // SAFETY: the value is read during the call, and its size is passed
    // with it. A window that is already gone only makes the call fail.
    let result = unsafe {
        DwmSetWindowAttribute(
            hwnd as HWND,
            DWMWA_NCRENDERING_POLICY as u32,
            std::ptr::from_ref(&policy).cast(),
            size_of_val(&policy) as u32,
        )
    };
    if result < 0 {
        log::warn!("Windows did not take the window frame policy: {result:#010x}");
    }
}

/// Left, top, right and bottom edges, in screen pixels.
#[cfg(any(windows, test))]
type Edges = [i32; 4];

/// Winit removes the caption before it sends the monitor bounds. In that
/// first frame the outer rectangle still includes the invisible maximized
/// borders. Keep the existing client until the window actually moves.
#[cfg(any(windows, test))]
fn fullscreen_client([asked, previous, client]: [Edges; 3]) -> Edges {
    if asked == previous && client[2] > client[0] && client[3] > client[1] {
        client
    } else {
        asked
    }
}

/// What a window that asks for exactly `screen` gets instead: one pixel past
/// the screen, on the first side (bottom, top, right, left) where no other
/// screen would show that pixel. `shown` says whether a strip is on a screen.
#[cfg(any(windows, test))]
fn one_pixel_past(screen: Edges, shown: impl Fn(Edges) -> bool) -> Option<Edges> {
    let [left, top, right, bottom] = screen;
    [
        (
            [left, bottom, right, bottom + 1],
            [left, top, right, bottom + 1],
        ),
        ([left, top - 1, right, top], [left, top - 1, right, bottom]),
        (
            [right, top, right + 1, bottom],
            [left, top, right + 1, bottom],
        ),
        (
            [left - 1, top, left, bottom],
            [left - 1, top, right, bottom],
        ),
    ]
    .into_iter()
    .find(|(strip, _)| !shown(*strip))
    .map(|(_, grown)| grown)
}

/// Keep a full screen window with the Windows compositor.
///
/// A graphics driver may show an OpenGL window that exactly covers its
/// screen directly, around the compositor, and hand the screen back when the
/// window stops covering it. Each handover can show a black frame: seen with
/// Radeon graphics on entering and leaving full screen lyrics (#1345). A
/// window one pixel larger than its screen is composed like any other, so
/// every size the window is about to take is checked, after winit has had
/// its say, and one that matches a screen grows by a pixel off its edge.
#[cfg(windows)]
pub fn keep_fullscreen_with_compositor(hwnd: isize) {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
    };
    let hwnd = hwnd as HWND;
    // SAFETY: called on the window's own thread, as subclassing requires. The
    // procedure is a function of this program, and takes itself off the
    // window when the window is destroyed.
    let watching = unsafe {
        SetWindowSubclass(
            hwnd,
            Some(fullscreen_size::procedure),
            fullscreen_size::ID,
            0,
        )
    };
    if watching == 0 {
        log::warn!("could not watch the window's size for full screen");
        return;
    }
    // A window created in full screen has the screen's size already: ask for
    // it again, so that it is checked too.
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: the rectangle is filled during the call. A window that is
    // already gone only makes the calls fail.
    unsafe {
        if GetWindowRect(hwnd, &mut rect) != 0
            && fullscreen_size::past_the_screen([rect.left, rect.top, rect.right, rect.bottom])
                .is_some()
        {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(windows)]
mod fullscreen_size {
    use super::{Edges, fullscreen_client, one_pixel_past};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromRect,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SWP_NOMOVE, SWP_NOSIZE, WINDOWPOS, WM_NCDESTROY, WM_WINDOWPOSCHANGING,
    };

    /// Tells this subclass from any other on the window ("SPFS").
    pub const ID: usize = 0x5350_4653;

    fn rect(edges: Edges) -> RECT {
        RECT {
            left: edges[0],
            top: edges[1],
            right: edges[2],
            bottom: edges[3],
        }
    }

    /// The rectangle to take instead of `asked`, when `asked` is exactly a
    /// screen.
    pub fn past_the_screen(asked: Edges) -> Option<Edges> {
        // SAFETY: each call reads the rectangle, or fills the structure,
        // passed to it, during the call only.
        let monitor = unsafe { MonitorFromRect(&rect(asked), MONITOR_DEFAULTTONULL) };
        if monitor.is_null() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            rcMonitor: rect([0; 4]),
            rcWork: rect([0; 4]),
            dwFlags: 0,
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return None;
        }
        let screen = info.rcMonitor;
        if asked != [screen.left, screen.top, screen.right, screen.bottom] {
            return None;
        }
        one_pixel_past(asked, |strip| {
            !unsafe { MonitorFromRect(&rect(strip), MONITOR_DEFAULTTONULL) }.is_null()
        })
    }

    /// Sees every message before the window's own procedure, and changes one:
    /// the position the window is about to take.
    pub unsafe extern "system" fn procedure(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        _data: usize,
    ) -> LRESULT {
        // A maximized, undecorated winit window normally limits the client
        // area to rcWork. In borderless fullscreen winit drops WS_CAPTION.
        if message == windows_sys::Win32::UI::WindowsAndMessaging::WM_NCCALCSIZE
            && wparam != 0
            && lparam != 0
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                GWL_STYLE, GetWindowLongW, NCCALCSIZE_PARAMS, WS_CAPTION, WS_MAXIMIZE,
            };
            // SAFETY: hwnd belongs to this live subclass invocation.
            let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
            if style & (WS_CAPTION | WS_MAXIMIZE) == WS_MAXIMIZE {
                // SAFETY: for WM_NCCALCSIZE with nonzero wparam, Windows
                // supplies writable parameters valid throughout this call.
                let params = unsafe { &mut *(lparam as *mut NCCALCSIZE_PARAMS) };
                let bounds = params.rgrc.map(|r| [r.left, r.top, r.right, r.bottom]);
                params.rgrc[0] = rect(fullscreen_client(bounds));
                return 0;
            }
        }
        if message == WM_NCDESTROY {
            // The last message a window gets.
            unsafe { RemoveWindowSubclass(hwnd, Some(procedure), id) };
        }
        // winit first: in full screen it may move the request to another
        // screen.
        let result = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
        if message != WM_WINDOWPOSCHANGING || lparam == 0 {
            return result;
        }
        // SAFETY: with this message Windows passes the position it is about
        // to apply, for the window to change.
        let position = unsafe { &mut *(lparam as *mut WINDOWPOS) };
        if position.flags & SWP_NOSIZE != 0 {
            return result;
        }
        let (mut x, mut y) = (position.x, position.y);
        if position.flags & SWP_NOMOVE != 0 {
            let mut current = rect([0; 4]);
            if unsafe { GetWindowRect(hwnd, &mut current) } == 0 {
                return result;
            }
            (x, y) = (current.left, current.top);
        }
        if let Some([left, top, right, bottom]) =
            past_the_screen([x, y, x + position.cx, y + position.cy])
        {
            position.x = left;
            position.y = top;
            position.cx = right - left;
            position.cy = bottom - top;
            position.flags &= !SWP_NOMOVE;
        }
        result
    }
}

/// The active backend matters: a Wayland session can also host X11 windows.
/// winit's Wayland backend cannot change a window's stacking level.
pub fn supports_window_level(display: raw_window_handle::RawDisplayHandle) -> bool {
    !matches!(display, raw_window_handle::RawDisplayHandle::Wayland(_))
}

/// Whether the mini player can keep its window without a taskbar entry.
/// Windows and X11 can; Wayland has no protocol for it, and macOS has the
/// Dock instead of a taskbar.
pub fn supports_hiding_from_taskbar(display: raw_window_handle::RawDisplayHandle) -> bool {
    use raw_window_handle::RawDisplayHandle;
    matches!(
        display,
        RawDisplayHandle::Windows(_) | RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_)
    )
}

/// Keeps an X11 window out of the taskbar with `_NET_WM_STATE_SKIP_TASKBAR`.
///
/// winit can only do this on Windows, so this asks the window manager
/// directly. A window that is not mapped yet carries the state in its
/// property, which the window manager reads when it maps the window; a
/// mapped one asks the window manager, as EWMH requires. Any other handle is
/// left alone.
#[cfg(target_os = "linux")]
pub fn skip_x11_taskbar(window: raw_window_handle::RawWindowHandle) {
    use raw_window_handle::RawWindowHandle;
    let window = match window {
        RawWindowHandle::Xlib(handle) => match u32::try_from(handle.window) {
            Ok(window) => window,
            Err(_) => return,
        },
        RawWindowHandle::Xcb(handle) => handle.window.get(),
        _ => return,
    };
    if let Err(error) = x11::skip_taskbar(window) {
        log::warn!("could not hide the mini player from the taskbar: {error}");
    }
}

#[cfg(target_os = "linux")]
mod x11 {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, MapState, PropMode,
    };
    use x11rb::wrapper::ConnectionExt as _;

    /// `_NET_WM_STATE_ADD` in a `_NET_WM_STATE` client message.
    const ADD: u32 = 1;
    /// The request comes from an ordinary application.
    const FROM_APPLICATION: u32 = 1;

    pub(super) fn skip_taskbar(window: u32) -> Result<(), Box<dyn std::error::Error>> {
        let (connection, screen) = x11rb::connect(None)?;
        let root = connection.setup().roots[screen].root;
        let state = connection
            .intern_atom(false, b"_NET_WM_STATE")?
            .reply()?
            .atom;
        let skip = connection
            .intern_atom(false, b"_NET_WM_STATE_SKIP_TASKBAR")?
            .reply()?
            .atom;
        let mapped =
            connection.get_window_attributes(window)?.reply()?.map_state != MapState::UNMAPPED;
        if mapped {
            let event = ClientMessageEvent::new(32, window, state, message_data(skip));
            connection.send_event(
                false,
                root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                event,
            )?;
        } else {
            connection.change_property32(
                PropMode::APPEND,
                window,
                state,
                AtomEnum::ATOM,
                &[skip],
            )?;
        }
        connection.flush()?;
        Ok(())
    }

    /// The `_NET_WM_STATE` request that adds one state.
    pub(super) fn message_data(atom: u32) -> [u32; 5] {
        [ADD, atom, 0, FROM_APPLICATION, 0]
    }
}

/// The main window's smallest size with no side panel open. The page and
/// its top bar fit beside the narrowest sidebar from here.
pub const MAIN_MIN_SIZE: [f32; 2] = [760.0, 520.0];

/// A remembered main window size to open at, or `None` for the default. Under
/// the minimum is not a size anyone chose, since the window cannot be dragged
/// that small, and opening at it leaves a window too small to find (#704).
pub fn usable_size(size: Option<[f32; 2]>) -> Option<[f32; 2]> {
    size.filter(|size| size[0] >= MAIN_MIN_SIZE[0] && size[1] >= MAIN_MIN_SIZE[1])
}

/// The size, in egui points at egui's `zoom`, to give back a main window
/// whose inner size `inner` the system left under the minimum, or `None`
/// when it is not. Windows does this when the monitor the window was on goes
/// away: it moves the window to another one at a size far under its minimum,
/// which no drag could make, so it is too small to find or use (#704). Only
/// the edges under the minimum grow; a size of zero is a window not shown.
pub fn refit_size(inner: egui::Vec2, zoom: f32) -> Option<egui::Vec2> {
    let size = inner * zoom;
    let min = egui::Vec2::from(MAIN_MIN_SIZE);
    // A point of slack for rounding between physical pixels and points.
    let under = size.x < min.x - 1.0 || size.y < min.y - 1.0;
    (under && size.x > 0.0 && size.y > 0.0).then(|| size.max(min) / zoom)
}

static FIXED_SIZE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the main window keeps one size it was given, as demo shots ask,
/// so the interface must not raise its minimum.
pub fn fixed_size() -> bool {
    FIXED_SIZE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Pins the main window to the size it is created with.
pub fn set_fixed_size(on: bool) {
    FIXED_SIZE.store(on, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_window_points_arm_at_the_store_pack_and_others_at_the_guide() {
        use fastframe_graphics::{Cause, Trouble};
        let english = crate::i18n::Locale::English;
        let details = "egui_glow requires opengl 2.0+";
        let arm = no_window_dialog(
            english,
            &Trouble::new(
                "Spotifast",
                Cause::WindowsOnArm,
                details,
                Some(DOWNLOAD_PAGE),
            ),
        );
        assert!(arm.body.contains("Compatibility Pack"));
        assert!(
            arm.link
                .as_deref()
                .is_some_and(|link| link.starts_with("ms-windows-store:"))
        );

        let x64 = no_window_dialog(
            english,
            &Trouble::new(
                "Spotifast",
                Cause::NoGraphicsDriver,
                details,
                Some(DOWNLOAD_PAGE),
            ),
        );
        assert_eq!(x64.title, "Spotifast cannot open its window");
        assert_eq!(x64.link.as_deref(), Some(DOWNLOAD_PAGE));
        assert!(x64.body.contains("OpenGL 2.0"));
        assert!(x64.body.contains("virtual machine"));
        assert!(x64.body.contains(DOWNLOAD_PAGE));
        assert!(!x64.body.contains("{url}"));
        assert_eq!(
            (x64.open_label.as_str(), x64.close_label.as_str()),
            ("Open page", "Close")
        );
    }

    #[test]
    fn only_the_wayland_backend_lacks_window_level_control() {
        use raw_window_handle::{
            RawDisplayHandle, WaylandDisplayHandle, XcbDisplayHandle, XlibDisplayHandle,
        };
        let wayland = WaylandDisplayHandle::new(std::ptr::NonNull::dangling());
        assert!(!supports_window_level(RawDisplayHandle::Wayland(wayland)));
        assert!(supports_window_level(RawDisplayHandle::Xlib(
            XlibDisplayHandle::new(None, 0)
        )));
        assert!(supports_window_level(RawDisplayHandle::Xcb(
            XcbDisplayHandle::new(None, 0)
        )));
    }

    #[test]
    fn only_windows_and_x11_can_hide_the_mini_player_from_the_taskbar() {
        use raw_window_handle::{
            AppKitDisplayHandle, RawDisplayHandle, WaylandDisplayHandle, WindowsDisplayHandle,
            XcbDisplayHandle, XlibDisplayHandle,
        };
        let wayland = WaylandDisplayHandle::new(std::ptr::NonNull::dangling());
        assert!(!supports_hiding_from_taskbar(RawDisplayHandle::Wayland(
            wayland
        )));
        assert!(!supports_hiding_from_taskbar(RawDisplayHandle::AppKit(
            AppKitDisplayHandle::new()
        )));
        assert!(supports_hiding_from_taskbar(RawDisplayHandle::Windows(
            WindowsDisplayHandle::new()
        )));
        assert!(supports_hiding_from_taskbar(RawDisplayHandle::Xlib(
            XlibDisplayHandle::new(None, 0)
        )));
        assert!(supports_hiding_from_taskbar(RawDisplayHandle::Xcb(
            XcbDisplayHandle::new(None, 0)
        )));
    }

    /// EWMH's layout: add, the state, no second state, from an application.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_skip_taskbar_request_adds_one_state_as_an_application() {
        assert_eq!(x11::message_data(42), [1, 42, 0, 1, 0]);
    }

    /// Needs an X server (`DISPLAY`), so it is not part of the ordinary
    /// suite. The window is never mapped, so nothing appears on screen.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs an X server"]
    fn an_unmapped_x11_window_keeps_its_states_and_skips_the_taskbar() {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, CreateWindowAux, WindowClass};
        use x11rb::wrapper::ConnectionExt as _;

        let (connection, screen) = x11rb::connect(None).expect("an X server");
        let root = connection.setup().roots[screen].root;
        let window = connection.generate_id().unwrap();
        connection
            .create_window(
                0,
                window,
                root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new(),
            )
            .unwrap();
        let atom = |name: &[u8]| {
            connection
                .intern_atom(false, name)
                .unwrap()
                .reply()
                .unwrap()
                .atom
        };
        let state = atom(b"_NET_WM_STATE");
        let above = atom(b"_NET_WM_STATE_ABOVE");
        let skip = atom(b"_NET_WM_STATE_SKIP_TASKBAR");
        connection
            .change_property32(
                x11rb::protocol::xproto::PropMode::REPLACE,
                window,
                state,
                AtomEnum::ATOM,
                &[above],
            )
            .unwrap();
        connection.flush().unwrap();

        x11::skip_taskbar(window).unwrap();

        let states: Vec<u32> = connection
            .get_property(false, window, state, AtomEnum::ATOM, 0, 16)
            .unwrap()
            .reply()
            .unwrap()
            .value32()
            .unwrap()
            .collect();
        connection.destroy_window(window).unwrap();
        connection.flush().unwrap();
        assert_eq!(states, vec![above, skip]);
    }

    #[test]
    fn fullscreen_keeps_the_client_origin_through_the_caption_change() {
        for x in [0, -1920] {
            let frame = [x - 8, -8, x + 1928, 1040];
            let work = [x, 0, x + 1920, 1032];
            let full = [x, 0, x + 1920, 1081];
            assert_eq!(fullscreen_client([frame, frame, work]), work);
            assert_eq!(fullscreen_client([full, frame, work]), full);
            assert_eq!(fullscreen_client([full, full, full]), full);
            assert_eq!(fullscreen_client([full, full, [0; 4]]), full);
        }
    }

    /// A main window left far under its minimum, as Windows leaves one after
    /// its monitor goes away (#704), grows back to the minimum on the edges
    /// that are short; one at or above it is left alone.
    #[test]
    fn a_window_the_size_of_its_screen_goes_one_pixel_past_a_free_edge() {
        let screen = [0, 0, 1920, 1080];
        // Alone: off the bottom.
        assert_eq!(one_pixel_past(screen, |_| false), Some([0, 0, 1920, 1081]));
        // A screen below would show that pixel: off the top instead.
        let below = |strip: Edges| strip[1] >= 1080;
        assert_eq!(one_pixel_past(screen, below), Some([0, -1, 1920, 1080]));
        // Screens below and above: off the right.
        let stacked = |strip: Edges| strip[1] >= 1080 || strip[3] <= 0;
        assert_eq!(one_pixel_past(screen, stacked), Some([0, 0, 1921, 1080]));
        // And one to the right: off the left.
        let left_free = |strip: Edges| strip[2] > 0;
        assert_eq!(one_pixel_past(screen, left_free), Some([-1, 0, 1920, 1080]));
        // Screens all round: nowhere to go, so the size asked for stands.
        assert_eq!(one_pixel_past(screen, |_| true), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_window_asked_to_cover_its_screen_exactly_ends_up_one_pixel_larger() {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindowRect,
            RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER,
            SetWindowPos, UnregisterClassW, WNDCLASSW, WS_POPUP,
        };
        let class: Vec<u16> = "SpotifastFullscreenSizeTest\0".encode_utf16().collect();
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let descriptor = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..unsafe { std::mem::zeroed() }
        };
        assert_ne!(unsafe { RegisterClassW(&descriptor) }, 0);
        // Never shown: only its size is under test.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                10,
                10,
                100,
                100,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            )
        };
        assert!(!hwnd.is_null());
        keep_fullscreen_with_compositor(hwnd as isize);
        let edges = || {
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            assert_ne!(unsafe { GetWindowRect(hwnd, &mut rect) }, 0);
            [rect.left, rect.top, rect.right, rect.bottom]
        };
        assert_eq!(edges(), [10, 10, 110, 110], "an ordinary size stands");
        // The primary screen starts at the origin.
        let (width, height) =
            unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        // How far the window reaches past the screen, when it covers it.
        let past = || {
            let [left, top, right, bottom] = edges();
            assert!(left <= 0 && top <= 0 && right >= width && bottom >= height);
            (right - left - width) + (bottom - top - height)
        };
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe { SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, width, height, flags) };
        assert_eq!(past(), 1, "one pixel past the screen, on one side");
        unsafe { SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 300, 200, flags) };
        assert_eq!(edges(), [0, 0, 300, 200]);
        // A size alone is checked against where the window is.
        let size_only = flags | SWP_NOMOVE;
        unsafe { SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, width, height, size_only) };
        assert_eq!(past(), 1);
        unsafe {
            DestroyWindow(hwnd);
            UnregisterClassW(class.as_ptr(), instance);
        }
    }

    #[test]
    fn a_window_left_under_the_minimum_grows_back_to_it() {
        use egui::vec2;
        let min = vec2(MAIN_MIN_SIZE[0], MAIN_MIN_SIZE[1]);
        assert_eq!(refit_size(vec2(247.0, 261.0), 1.0), Some(min));
        assert_eq!(
            refit_size(vec2(1240.0, 261.0), 1.0),
            Some(vec2(1240.0, MAIN_MIN_SIZE[1]))
        );
        // egui's zoom shrinks the points the window is measured in.
        assert_eq!(refit_size(vec2(200.0, 200.0), 2.0), Some(min / 2.0));
        assert_eq!(refit_size(min / 2.0, 2.0), None);
        for size in [min, min - vec2(0.5, 0.5), vec2(1240.0, 800.0)] {
            assert_eq!(refit_size(size, 1.0), None);
        }
        // Nothing to grow when the window reports no size at all.
        assert_eq!(refit_size(egui::Vec2::ZERO, 1.0), None);
    }

    /// A remembered size under the minimum is not one anyone chose, since the
    /// window cannot be dragged that small. It is not restored, so the window
    /// opens at its default size instead.
    #[test]
    fn a_remembered_size_below_the_minimum_is_not_restored() {
        assert_eq!(usable_size(Some([64.0, 64.0])), None);
        assert_eq!(usable_size(Some([MAIN_MIN_SIZE[0] - 1.0, 800.0])), None);
        assert_eq!(usable_size(Some([1240.0, MAIN_MIN_SIZE[1] - 1.0])), None);
        assert_eq!(usable_size(None), None);
        for size in [MAIN_MIN_SIZE, [1240.0, 800.0], [1920.0, 1129.0]] {
            assert_eq!(usable_size(Some(size)), Some(size));
        }
    }
}
