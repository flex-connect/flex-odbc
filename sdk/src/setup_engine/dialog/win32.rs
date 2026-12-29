/// The Win32 adapter. Construction allocates no window; `run` creates and
/// destroys one dialog window owned by `owner`.
pub struct Win32Dialog {
    owner: isize,
    tester: Box<dyn ConnectionTester>,
    enumerator: Box<dyn Enumerator>,
}

impl Win32Dialog {
    /// `owner` is the installer-supplied parent `HWND` as an isize; `tester`
    /// runs each Test click and `enumerator` each List click against the live
    /// host path.
    pub fn new(
        owner: isize,
        tester: Box<dyn ConnectionTester>,
        enumerator: Box<dyn Enumerator>,
    ) -> Self {
        Self {
            owner,
            tester,
            enumerator,
        }
    }

    /// Run the model's Test against this dialog's injected tester. The Win32
    /// handler reaches the same tester through `DialogState::test_connection`.
    #[cfg(test)]
    pub(super) fn test_model(&mut self, model: &mut DialogModel) -> TestStatus {
        model.test_connection(self.tester.as_mut()).clone()
    }
}

impl SetupDialog for Win32Dialog {
    fn run(&mut self, plan: &DialogPlan) -> DialogOutcome {
        run(
            self.owner,
            plan,
            self.tester.as_mut(),
            self.enumerator.as_mut(),
        )
    }
}

#[cfg(test)]
use super::TestStatus;

use super::SetupDialog;

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows_sys::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateFontIndirectW, DEFAULT_GUI_FONT, DT_CALCRECT, DT_NOPREFIX,
    DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW, GetMonitorInfoW, GetStockObject, GetSysColor,
    GetSysColorBrush, GetTextExtentPoint32W, GetTextMetricsW, HDC, HFONT, HGDIOBJ,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, SelectObject, SetBkMode,
    SetTextColor, TEXTMETRICW, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleHandleExW,
};
use windows_sys::Win32::UI::Controls::{INITCOMMONCONTROLSEX, InitCommonControlsEx};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, IsWindowEnabled, SetFocus,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClientRect, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, IsDialogMessageW, IsIconic, IsWindow, MSG, MessageBoxW,
    MoveWindow, NONCLIENTMETRICSW, PostQuitMessage, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN,
    SPI_GETNONCLIENTMETRICS, SPI_GETWORKAREA, SendMessageW, SetWindowLongPtrW, SetWindowPos,
    SetWindowTextW, ShowWindow, SystemParametersInfoW, TranslateMessage, UnregisterClassW,
    WM_SETFONT, WNDCLASSW,
};

use super::{
    ConnectionTester, ControlKind, DialogField, DialogModel, DialogOutcome, DialogPlan,
    ES_AUTOHSCROLL, Enumerator, LABEL_GAP, MIN_LABEL_WIDTH, ROW_HEIGHT, WS_BORDER, control_kind,
    control_style, label_column_width, test_status_display_text,
};

// Window styles and messages; pinned so the adapter does not depend on the
// SDK header spellings.
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
#[cfg(test)]
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;

const WM_SETFONT_REDRAW: usize = 1;

const ES_READONLY: u32 = 0x0800;
const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const BS_AUTOCHECKBOX: u32 = 0x0000_0003;
const BS_PUSHBUTTON: u32 = 0x0000_0000;
const BS_DEFPUSHBUTTON: u32 = 0x0000_0001;
const BS_TYPEMASK: u32 = 0x0000_000F;
const BS_CHECKBOX: u32 = 0x0000_0002;
const BS_3STATE: u32 = 0x0000_0005;
const BS_AUTO3STATE: u32 = 0x0000_0006;
const CBS_DROPDOWNLIST: u32 = 0x0003;
const CBS_HASSTRINGS: u32 = 0x0200;
const SS_RIGHT: u32 = 0x0002;
const SS_NOPREFIX: u32 = 0x0080;
const SS_CENTERIMAGE: u32 = 0x0200;

const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_CLOSE: u32 = 0x0010;
const WM_COMMAND: u32 = 0x0111;
#[cfg(test)]
const WM_QUIT: u32 = 0x0012;
const WM_KEYDOWN: u32 = 0x0100;
const WM_VSCROLL: u32 = 0x0115;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_NOTIFY: u32 = 0x004E;
const WM_CTLCOLORBTN: u32 = 0x0135;
const WM_CTLCOLORSTATIC: u32 = 0x0138;

const BN_CLICKED: u32 = 0;
#[cfg(test)]
const CBN_SELCHANGE: u32 = 1;
const EN_CHANGE: u32 = 0x0300;

const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;
const BST_CHECKED: usize = 1;
const CB_ADDSTRING: u32 = 0x0143;
const CB_GETCURSEL: u32 = 0x0147;
const CB_SETCURSEL: u32 = 0x014E;
#[cfg(test)]
const CB_GETDROPPEDCONTROLRECT: u32 = 0x0152;
const CB_GETITEMHEIGHT: u32 = 0x0154;
const CB_SETITEMHEIGHT: u32 = 0x0153;

const TCM_FIRST: u32 = 0x1300;
const TCM_INSERTITEMW: u32 = TCM_FIRST + 62;
const TCM_GETCURSEL: u32 = TCM_FIRST + 11;
const TCM_ADJUSTRECT: u32 = TCM_FIRST + 40;
const TCIF_TEXT: u32 = 0x0001;
const TCN_SELCHANGE: u32 = 0xFFFF_FDD9;

const SB_LINEUP: usize = 0;
const SB_LINEDOWN: usize = 1;
const SB_PAGEUP: usize = 2;
const SB_PAGEDOWN: usize = 3;
const SB_THUMBPOSITION: usize = 4;
const SB_THUMBTRACK: usize = 5;
const SB_TOP: usize = 6;
const SB_BOTTOM: usize = 7;

const SBS_VERT: u32 = 0x0001;
const SBM_SETRANGE: u32 = 0x00E2;
const SBM_SETPOS: u32 = 0x00E0;
const WS_VSCROLL: u32 = 0x0020_0000;

const VK_ESCAPE: usize = 0x1B;
const VK_RETURN: usize = 0x0D;
const VK_PRIOR: usize = 0x21;
const VK_NEXT: usize = 0x22;

const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;
const GWLP_USERDATA: i32 = -21;
const GWL_STYLE: i32 = -16;
const GWL_EXSTYLE: i32 = -20;
#[cfg(test)]
const GWLP_HINSTANCE: i32 = -6;
#[cfg(test)]
const PM_REMOVE: u32 = 0x0001;
#[cfg(test)]
const WM_APP: u32 = 0x8000;
const COLOR_WINDOW: i32 = 5;
const COLOR_WINDOWTEXT: i32 = 8;
const COLOR_BTNFACE: i32 = 15;
const COLOR_GRAYTEXT: i32 = 17;
#[cfg(test)]
const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;

const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;

const MB_OK: u32 = 0;
const MB_ICONWARNING: u32 = 0x0030;

const TERMINAL_ID: i32 = 1;
const CANCEL_ID: i32 = 2;
const NAME_ID: i32 = 3;
const TEST_ID: i32 = 4;
const STATUS_ID: i32 = 5;
const FIELD_ID_BASE: i32 = 100;

const WINDOW_WIDTH: i32 = 500;
// Fixed client height: with the dialog frame this is ~590 physical px at
// 150% scaling, the height the eight-field layout needs. Keeping it
// constant means changing auth type or status text never resizes the
// window; the field page absorbs the difference.
const WINDOW_CLIENT_HEIGHT: i32 = 354;
const MARGIN: i32 = 8;
const SECTION_GAP: i32 = MARGIN;
const TAB_HEIGHT: i32 = 38;
const NAME_HEIGHT: i32 = 34;
const CONTROL_HEIGHT: i32 = 24;
// A CBS_DROPDOWNLIST combo's closed window is its selection field plus
// the frame, which adds 6 logical px at 96 DPI. Size the selection field
// so the closed combo matches CONTROL_HEIGHT and the edit controls.
const COMBO_FRAME_HEIGHT: i32 = 6;
const COMBO_SELECTION_HEIGHT: i32 = CONTROL_HEIGHT - COMBO_FRAME_HEIGHT;
const COMBO_VISIBLE_ITEMS: i32 = 6;
const MAX_STATUS_LINES: i32 = 6;
const SCROLL_WIDTH: i32 = 16;
// Off-page field controls stay WS_VISIBLE (dialog tab navigation skips
// hidden windows) but are parked outside the client area.
const OFFSCREEN_Y: i32 = -10_000;

#[derive(Clone)]
struct Control {
    id: i32,
    key: String,
    kind: ControlKind,
    choices: Vec<String>,
    disabled: bool,
    label: HWND,
    input: HWND,
}

#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TestPanic {
    None,
    InitUi,
    LoopBody,
    WindowProc,
    GetMessageError,
}

#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TestScript {
    None,
    Close,
    QuitWith(i32),
}

#[cfg(test)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct UnregisterProbe {
    calls: usize,
    succeeded: bool,
}

#[cfg(test)]
#[derive(Clone, Default)]
struct RunProbe {
    window: isize,
    window_hinstance: isize,
    hinstance: isize,
    user_data_before_destroy: isize,
    window_alive_after_destroy: bool,
    status_text: String,
    class_name: Vec<u16>,
    class_existed_during_loop: bool,
    state_drops: usize,
}

#[cfg(test)]
type ShowMessageHook = Box<dyn FnOnce(&str)>;

#[cfg(test)]
thread_local! {
    static TEST_PANIC: Cell<TestPanic> = const { Cell::new(TestPanic::None) };
    static TEST_SCRIPT: Cell<TestScript> = const { Cell::new(TestScript::None) };
    static HEADLESS: Cell<bool> = const { Cell::new(false) };
    static SHOW_MESSAGE_HOOK: RefCell<Option<ShowMessageHook>> = const { RefCell::new(None) };
    static CLASS_NAME_OVERRIDE: RefCell<Option<Vec<u16>>> = const { RefCell::new(None) };
    static LAST_RUN_PROBE: RefCell<RunProbe> = RefCell::new(RunProbe::default());
    static DIALOG_STATE_DROPS: Cell<usize> = const { Cell::new(0) };
    static UNREGISTER_FAILURES: Cell<usize> = const { Cell::new(0) };
    static LAST_UNREGISTER_PROBE: Cell<UnregisterProbe> =
        const { Cell::new(UnregisterProbe { calls: 0, succeeded: false }) };
    static FORCE_MODULE_HANDLE_FAILURE: Cell<bool> = const { Cell::new(false) };
}

#[cfg(test)]
fn test_panic() -> TestPanic {
    TEST_PANIC.with(Cell::get)
}

#[cfg(test)]
fn set_test_panic(panic: TestPanic) {
    TEST_PANIC.with(|cell| cell.set(panic));
}

#[cfg(test)]
fn set_test_script(script: TestScript) {
    TEST_SCRIPT.with(|cell| cell.set(script));
}

#[cfg(test)]
fn set_headless(headless: bool) {
    HEADLESS.with(|cell| cell.set(headless));
}

fn headless() -> bool {
    #[cfg(test)]
    {
        HEADLESS.with(Cell::get)
    }
    #[cfg(not(test))]
    {
        false
    }
}

#[cfg(test)]
fn set_show_message_hook(hook: impl FnOnce(&str) + 'static) {
    SHOW_MESSAGE_HOOK.with(|slot| *slot.borrow_mut() = Some(Box::new(hook)));
}

#[cfg(test)]
fn set_class_name_override(name: Option<Vec<u16>>) {
    CLASS_NAME_OVERRIDE.with(|slot| *slot.borrow_mut() = name);
}

#[cfg(test)]
fn set_unregister_failures(count: usize) {
    UNREGISTER_FAILURES.with(|cell| cell.set(count));
}

#[cfg(test)]
fn last_unregister_probe() -> UnregisterProbe {
    LAST_UNREGISTER_PROBE.with(Cell::get)
}

#[cfg(test)]
fn set_module_handle_failure(fail: bool) {
    FORCE_MODULE_HANDLE_FAILURE.with(|cell| cell.set(fail));
}

#[cfg(test)]
fn last_run_probe() -> RunProbe {
    LAST_RUN_PROBE.with(|probe| {
        let mut probe = probe.borrow().clone();
        probe.state_drops = DIALOG_STATE_DROPS.with(Cell::get);
        probe
    })
}

#[cfg(test)]
fn maybe_panic(which: TestPanic) {
    if test_panic() == which {
        panic!("test-injected panic: {which:?}");
    }
}

#[cfg(test)]
fn reset_run_probe() {
    LAST_RUN_PROBE.with(|probe| *probe.borrow_mut() = RunProbe::default());
}

#[cfg(test)]
fn record_hinstance(hinstance: HINSTANCE) {
    LAST_RUN_PROBE.with(|probe| probe.borrow_mut().hinstance = hinstance as isize);
}

#[cfg(test)]
fn record_window(hwnd: HWND) {
    LAST_RUN_PROBE.with(|probe| probe.borrow_mut().window = hwnd as isize);
}

#[cfg(test)]
fn record_window_hinstance(hwnd: HWND) {
    // SAFETY: hwnd is a live window.
    let hinstance = unsafe { GetWindowLongPtrW(hwnd, GWLP_HINSTANCE) };
    LAST_RUN_PROBE.with(|probe| probe.borrow_mut().window_hinstance = hinstance);
}

#[cfg(test)]
fn record_user_data_before_destroy(user_data: isize) {
    LAST_RUN_PROBE.with(|probe| probe.borrow_mut().user_data_before_destroy = user_data);
}

#[cfg(test)]
fn record_window_alive_after_destroy(alive: bool) {
    LAST_RUN_PROBE.with(|probe| probe.borrow_mut().window_alive_after_destroy = alive);
}

#[cfg(test)]
fn record_status_text(text: String) {
    LAST_RUN_PROBE.with(|probe| probe.borrow_mut().status_text = text);
}

#[cfg(test)]
fn record_class_name(name: &[u16]) {
    LAST_RUN_PROBE.with(|probe| probe.borrow_mut().class_name = name.to_vec());
}

#[cfg(test)]
fn record_class_during_loop(existed: bool) {
    LAST_RUN_PROBE.with(|probe| probe.borrow_mut().class_existed_during_loop = existed);
}

struct DialogState<'a> {
    model: RefCell<DialogModel>,
    tester: RefCell<&'a mut dyn ConnectionTester>,
    outcome: RefCell<Option<DialogOutcome>>,
    done: Cell<bool>,
    panicked: Cell<bool>,
    tab: Cell<HWND>,
    scroll: Cell<HWND>,
    name_label: Cell<HWND>,
    name_edit: Cell<HWND>,
    terminal: Cell<HWND>,
    cancel: Cell<HWND>,
    test: Cell<HWND>,
    status: Cell<HWND>,
    controls: RefCell<Vec<Control>>,
    field_top: Cell<i32>,
    field_page: Cell<i32>,
    input_width: Cell<i32>,
    input_x: Cell<i32>,
    label_column_width: Cell<i32>,
    page_top: Cell<i32>,
    tab_height: Cell<i32>,
    status_top: Cell<i32>,
    status_height: Cell<i32>,
    button_y: Cell<i32>,
    line_height: Cell<i32>,
    max_status_height: Cell<i32>,
    combo_item_height: Cell<i32>,
    font: Cell<HFONT>,
    font_is_stock: Cell<bool>,
}

impl<'a> DialogState<'a> {
    fn new(
        plan: &DialogPlan,
        tester: &'a mut dyn ConnectionTester,
        _enumerator: &'a mut dyn Enumerator,
    ) -> Self {
        Self {
            model: RefCell::new(DialogModel::new(plan)),
            tester: RefCell::new(tester),
            outcome: RefCell::new(None),
            done: Cell::new(false),
            panicked: Cell::new(false),
            tab: Cell::new(ptr::null_mut()),
            scroll: Cell::new(ptr::null_mut()),
            name_label: Cell::new(ptr::null_mut()),
            name_edit: Cell::new(ptr::null_mut()),
            terminal: Cell::new(ptr::null_mut()),
            cancel: Cell::new(ptr::null_mut()),
            test: Cell::new(ptr::null_mut()),
            status: Cell::new(ptr::null_mut()),
            controls: RefCell::new(Vec::new()),
            field_top: Cell::new(MARGIN),
            field_page: Cell::new(0),
            input_width: Cell::new(0),
            input_x: Cell::new(MARGIN),
            label_column_width: Cell::new(MIN_LABEL_WIDTH),
            page_top: Cell::new(MARGIN),
            tab_height: Cell::new(0),
            status_top: Cell::new(MARGIN),
            status_height: Cell::new(0),
            button_y: Cell::new(MARGIN),
            line_height: Cell::new(16),
            max_status_height: Cell::new(16 * MAX_STATUS_LINES),
            combo_item_height: Cell::new(16),
            font: Cell::new(ptr::null_mut()),
            font_is_stock: Cell::new(false),
        }
    }

    /// Run the model's Test against the injected tester; the dialog never
    /// chooses a tester of its own.
    fn test_connection(&self) {
        let mut model = self.model.borrow_mut();
        let mut tester = self.tester.borrow_mut();
        let _ = model.test_connection(&mut **tester);
    }
}

#[cfg(test)]
impl Drop for DialogState<'_> {
    fn drop(&mut self) {
        DIALOG_STATE_DROPS.with(|count| count.set(count.get() + 1));
    }
}

/// Owns the single `Box::into_raw` allocation and reclaims it with
/// `Box::from_raw` exactly once.
struct StateBox<'a> {
    ptr: *mut DialogState<'a>,
}

impl<'a> StateBox<'a> {
    fn new(state: Box<DialogState<'a>>) -> Self {
        Self {
            ptr: Box::into_raw(state),
        }
    }

    fn as_ref(&self) -> &DialogState<'a> {
        // SAFETY: the pointer came from `Box::into_raw` and is non-null until
        // `take` moves it out.
        unsafe { &*self.ptr }
    }

    fn raw(&self) -> *mut DialogState<'a> {
        self.ptr
    }

    fn take(mut self) -> Box<DialogState<'a>> {
        let ptr = std::mem::replace(&mut self.ptr, ptr::null_mut());
        // SAFETY: the pointer came from `Box::into_raw` and is taken once.
        unsafe { Box::from_raw(ptr) }
    }
}

impl Drop for StateBox<'_> {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            let ptr = std::mem::replace(&mut self.ptr, ptr::null_mut());
            // SAFETY: the pointer came from `Box::into_raw` and is dropped
            // once if `take` did not run.
            unsafe {
                drop(Box::from_raw(ptr));
            }
        }
    }
}

/// One window class registration. `owned` is true only when this call's
/// `RegisterClassW` created the class.
struct ClassRegistration {
    name: Vec<u16>,
    hinstance: HINSTANCE,
    owned: bool,
}

/// Bounded attempts made to unregister an owned class before recording
/// the failure.
const UNREGISTER_ATTEMPTS: usize = 3;

/// Set when an owned class could not be unregistered within the retry
/// budget, so the failed outcome is recorded in production too.
static UNREGISTER_FAILED: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
fn unregister_failed() -> bool {
    UNREGISTER_FAILED.load(Ordering::Acquire)
}

/// Attempt one `UnregisterClassW` call. A test-only seam can force the
/// first calls to fail so the retry path is exercised deterministically.
fn try_unregister_class(name: &[u16], hinstance: HINSTANCE) -> bool {
    #[cfg(test)]
    if UNREGISTER_FAILURES.with(|cell| {
        let remaining = cell.get();
        if remaining > 0 {
            cell.set(remaining - 1);
            true
        } else {
            false
        }
    }) {
        return false;
    }
    // SAFETY: `name` is a NUL-terminated buffer that outlives the call and
    // `hinstance` is the module handle that registered the class.
    unsafe { UnregisterClassW(name.as_ptr(), hinstance) != 0 }
}

impl ClassRegistration {
    /// Unregister the class when this registration owns it, retrying a
    /// bounded number of times and recording the outcome. A reused class
    /// is left registered.
    unsafe fn unregister(self) {
        if !self.owned {
            return;
        }
        UNREGISTER_FAILED.store(false, Ordering::Release);
        let mut attempts = 0;
        while attempts < UNREGISTER_ATTEMPTS {
            attempts += 1;
            let removed = try_unregister_class(&self.name, self.hinstance);
            #[cfg(test)]
            if removed || attempts == UNREGISTER_ATTEMPTS {
                LAST_UNREGISTER_PROBE.with(|probe| {
                    probe.set(UnregisterProbe {
                        calls: attempts,
                        succeeded: removed,
                    });
                });
            }
            if removed {
                return;
            }
        }
        // Record the failed outcome in production; a leftover class is
        // repaired by the next registration's reuse path.
        UNREGISTER_FAILED.store(true, Ordering::Release);
    }
}

/// The per-module window class name: `FlexOdbcSetupDialog_<hex HINSTANCE>`.
fn dialog_class_name(hinstance: HINSTANCE) -> Vec<u16> {
    format!("FlexOdbcSetupDialog_{:X}\0", hinstance as usize)
        .encode_utf16()
        .collect()
}

/// Monotonic counter that keeps every dialog run's window class unique.
static RUN_CLASS_SERIAL: AtomicU64 = AtomicU64::new(0);

fn run_class_name(hinstance: HINSTANCE) -> Vec<u16> {
    #[cfg(test)]
    if let Some(name) = CLASS_NAME_OVERRIDE.with(|slot| slot.borrow().clone()) {
        return name;
    }
    let base = dialog_class_name(hinstance);
    let serial = RUN_CLASS_SERIAL.fetch_add(1, Ordering::Relaxed);
    let stem = String::from_utf16_lossy(&base[..base.len() - 1]);
    format!("{stem}_{serial}\0").encode_utf16().collect()
}

/// The module that owns `window_proc`, or `None` when the lookup fails.
fn dialog_module_handle() -> Option<HINSTANCE> {
    let mut module: HINSTANCE = ptr::null_mut();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: `window_proc` is an address inside this module and the
    // unchanged-refcount flag adds no reference to release.
    let ok =
        unsafe { GetModuleHandleExW(flags, window_proc as *const () as *const u16, &mut module) };
    #[cfg(test)]
    let ok = if FORCE_MODULE_HANDLE_FAILURE.with(Cell::get) {
        0
    } else {
        ok
    };
    if ok == 0 || module.is_null() {
        None
    } else {
        Some(module)
    }
}

fn init_common_controls() {
    static INIT: OnceLock<()> = OnceLock::new();
    // SAFETY: zeroed INITCOMMONCONTROLSEX is valid and the call takes it by
    // pointer.
    INIT.get_or_init(|| unsafe {
        let mut init: INITCOMMONCONTROLSEX = std::mem::zeroed();
        init.dwSize = std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32;
        // ICC_TAB_CLASSES
        init.dwICC = 0x0000_0008;
        InitCommonControlsEx(&init);
    });
}

fn register_dialog_class(name: &[u16], hinstance: HINSTANCE) -> Result<ClassRegistration, ()> {
    if name.is_empty() || name[0] == 0 || name.last() != Some(&0) {
        return Err(());
    }
    // SAFETY: zeroed WNDCLASSW is valid, name is NUL-terminated and outlives
    // the call, and `window_proc` matches the WNDPROC ABI.
    let atom = unsafe {
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.style = 0x0001 | 0x0002; // CS_VREDRAW | CS_HREDRAW
        class.lpfnWndProc = Some(window_proc);
        class.hInstance = hinstance;
        class.hbrBackground = (COLOR_BTNFACE as usize + 1) as *mut c_void;
        class.lpszClassName = name.as_ptr();
        RegisterClassW(&class)
    };
    if atom != 0 {
        return Ok(ClassRegistration {
            name: name.to_vec(),
            hinstance,
            owned: true,
        });
    }
    // SAFETY: GetLastError has no preconditions.
    let error = unsafe { GetLastError() };
    if error == ERROR_CLASS_ALREADY_EXISTS {
        return Ok(ClassRegistration {
            name: name.to_vec(),
            hinstance,
            owned: false,
        });
    }
    Err(())
}

#[cfg(test)]
fn class_exists(hinstance: HINSTANCE, name: &[u16]) -> bool {
    // SAFETY: zeroed WNDCLASSEXW is valid and name is NUL-terminated.
    unsafe {
        let mut info: windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSEXW = std::mem::zeroed();
        info.cbSize = std::mem::size_of_val(&info) as u32;
        windows_sys::Win32::UI::WindowsAndMessaging::GetClassInfoExW(
            hinstance,
            name.as_ptr(),
            &mut info,
        ) != 0
    }
}

/// RAII owner of the dialog window and its class registration.
struct DialogWindowGuard<'state, 'inner> {
    hwnd: HWND,
    class: Option<ClassRegistration>,
    armed: bool,
    state: Option<&'state DialogState<'inner>>,
}

impl<'state, 'inner> DialogWindowGuard<'state, 'inner> {
    #[cfg(test)]
    fn new(hwnd: HWND, class: ClassRegistration) -> Self {
        Self {
            hwnd,
            class: Some(class),
            armed: true,
            state: None,
        }
    }

    fn with_state(
        hwnd: HWND,
        class: ClassRegistration,
        state: &'state DialogState<'inner>,
    ) -> Self {
        Self {
            hwnd,
            class: Some(class),
            armed: true,
            state: Some(state),
        }
    }

    fn cleanup(&mut self) {
        if !self.armed {
            return;
        }
        self.armed = false;
        // SAFETY: `hwnd` is null-checked and `IsWindow` validates it.
        let live = !self.hwnd.is_null() && unsafe { IsWindow(self.hwnd) } != 0;
        if live {
            // SAFETY: hwnd is a live window; clearing user data first makes
            // a re-entrant WM_DESTROY see a null state.
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                DestroyWindow(self.hwnd);
            }
        }
        if let Some(class) = self.class.take() {
            // SAFETY: the class is no longer used by a window.
            unsafe {
                class.unregister();
            }
        }
    }
}

impl Drop for DialogWindowGuard<'_, '_> {
    fn drop(&mut self) {
        self.cleanup();
        if let Some(state) = self.state {
            release_font(state);
        }
    }
}

// SAFETY: hwnd is null, live, or already destroyed.
unsafe fn clear_user_data_and_destroy(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    // SAFETY: `hwnd` is non-null; `IsWindow` validates it.
    let live = unsafe { IsWindow(hwnd) } != 0;
    if !live {
        #[cfg(test)]
        record_window_alive_after_destroy(false);
        return;
    }
    // SAFETY: hwnd is a live window; clearing user data before DestroyWindow
    // makes a re-entrant WM_DESTROY see a null state.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    }
    #[cfg(test)]
    record_user_data_before_destroy(unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) });
    // SAFETY: hwnd is a live window.
    unsafe {
        DestroyWindow(hwnd);
    }
    #[cfg(test)]
    record_window_alive_after_destroy(unsafe { IsWindow(hwnd) } != 0);
}

fn next_get_message_result() -> Option<i32> {
    #[cfg(test)]
    if test_panic() == TestPanic::GetMessageError {
        set_test_panic(TestPanic::None);
        return Some(-1);
    }
    None
}

#[cfg(test)]
unsafe fn run_test_script(hwnd: HWND) {
    match TEST_SCRIPT.with(Cell::get) {
        TestScript::None => {}
        TestScript::Close => {
            // SAFETY: hwnd is a live window on this thread.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
        TestScript::QuitWith(code) => {
            // SAFETY: PostQuitMessage posts to the calling thread.
            unsafe {
                PostQuitMessage(code);
            }
        }
    }
}

/// Center `width` by `height` on `anchor` (or on `work` when there is no
/// anchor), then clamp so the whole dialog stays inside the work area.
fn centered_position(anchor: Option<RECT>, work: RECT, width: i32, height: i32) -> (i32, i32) {
    let (left, top, right, bottom) = match anchor {
        Some(rect) => (rect.left, rect.top, rect.right, rect.bottom),
        None => (work.left, work.top, work.right, work.bottom),
    };
    let x = left + (right - left - width) / 2;
    let y = top + (bottom - top - height) / 2;
    let max_x = (work.right - width).max(work.left);
    let max_y = (work.bottom - height).max(work.top);
    (x.clamp(work.left, max_x), y.clamp(work.top, max_y))
}

/// The work area of the monitor nearest to `owner`, falling back to the
/// primary monitor and finally the full screen.
fn monitor_work_area(owner: HWND) -> RECT {
    // SAFETY: `MONITORINFO` is plain-old data and zero is valid.
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    // SAFETY: a null handle asks for the primary monitor; a live handle is
    // validated by the system. Both return the nearest monitor.
    let monitor = unsafe { MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST) };
    if !monitor.is_null() {
        // SAFETY: monitor is non-null and info is a valid out-parameter.
        if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            return info.rcWork;
        }
    }
    // SAFETY: `RECT` is plain-old data and zero is valid.
    let mut work: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: work is a valid out-parameter for SPI_GETWORKAREA.
    if unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut c_void, 0)
    } != 0
    {
        return work;
    }
    // SAFETY: both metrics queries take a constant index.
    let width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    // SAFETY: both metrics queries take a constant index.
    let height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    }
}

/// Place the dialog centered on its owner window when the installer passed
/// a live, non-minimized handle; otherwise center it on the monitor work
/// area. Either way the result is clamped inside that work area.
fn dialog_position(owner: isize, width: i32, height: i32) -> (i32, i32) {
    let owner_hwnd = owner as HWND;
    let work = monitor_work_area(owner_hwnd);
    let mut anchor = None;
    if !owner_hwnd.is_null() {
        // SAFETY: IsWindow validates the installer-supplied handle.
        let live = unsafe { IsWindow(owner_hwnd) } != 0;
        // SAFETY: owner_hwnd is live when IsIconic is called.
        let iconic = live && unsafe { IsIconic(owner_hwnd) } != 0;
        if live && !iconic {
            // SAFETY: `RECT` is plain-old data and zero is valid.
            let mut rect: RECT = unsafe { std::mem::zeroed() };
            // SAFETY: owner_hwnd is live and rect is a valid out-parameter.
            if unsafe { GetWindowRect(owner_hwnd, &mut rect) } != 0
                && rect.right > rect.left
                && rect.bottom > rect.top
            {
                anchor = Some(rect);
            }
        }
    }
    centered_position(anchor, work, width, height)
}

#[allow(clippy::too_many_lines)]
pub(crate) fn run(
    owner: isize,
    plan: &DialogPlan,
    tester: &mut dyn ConnectionTester,
    _enumerator: &mut dyn Enumerator,
) -> DialogOutcome {
    init_common_controls();
    #[cfg(test)]
    reset_run_probe();
    let state = Box::new(DialogState::new(plan, tester, _enumerator));
    let title = format!("flex-odbc setup: {}", state.model.borrow().terminal_label());
    let Some(hinstance) = dialog_module_handle() else {
        return state.model.borrow().cancel();
    };
    let class_name = run_class_name(hinstance);
    let class = match register_dialog_class(&class_name, hinstance) {
        Ok(class) => class,
        Err(()) => return state.model.borrow().cancel(),
    };
    #[cfg(test)]
    {
        record_hinstance(hinstance);
        record_class_name(&class_name);
    }
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let client_height = initial_client_height();
    // SAFETY: `RECT` is plain-old data and zero is a valid bit pattern.
    let mut window_rect = RECT {
        left: 0,
        top: 0,
        right: WINDOW_WIDTH,
        bottom: client_height,
    };
    // SAFETY: `window_rect` is a valid in/out rectangle and the style flags
    // match the window created below.
    unsafe {
        AdjustWindowRectEx(&mut window_rect, style, 0, WS_EX_DLGMODALFRAME);
    }
    let window_width = window_rect.right - window_rect.left;
    let window_height = window_rect.bottom - window_rect.top;
    let (window_x, window_y) = dialog_position(owner, window_width, window_height);
    // SAFETY: class_name and title are NUL-terminated buffers alive for the
    // call; owner is the installer-supplied window handle and no Rust
    // reference is passed as the creation parameter.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            class_name.as_ptr(),
            title.as_ptr(),
            style,
            window_x,
            window_y,
            window_width,
            window_height,
            owner as HWND,
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        )
    };
    if hwnd.is_null() {
        // SAFETY: this call's registration is unused because no window was
        // created.
        unsafe { class.unregister() };
        release_font(&state);
        return state.model.borrow().cancel();
    }
    #[cfg(test)]
    {
        record_window(hwnd);
        record_window_hinstance(hwnd);
    }
    let state_box = StateBox::new(state);
    let state_ref = state_box.as_ref();
    let mut guard = DialogWindowGuard::with_state(hwnd, class, state_ref);
    // SAFETY: hwnd is live and state_box owns the state until teardown.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_box.raw() as isize);
    }

    // SAFETY: `hwnd` is live and `state_ref` stays valid until teardown.
    let init = || unsafe { init_ui(hwnd, state_ref) };
    let mut internal_error = catch_unwind(AssertUnwindSafe(init)).is_err();
    if !internal_error {
        #[cfg(test)]
        unsafe {
            run_test_script(hwnd);
        }
        if !headless() {
            // SAFETY: hwnd is live and init_ui populated its controls.
            unsafe {
                ShowWindow(hwnd, SW_SHOW);
                focus_initial(state_ref);
                reveal_focus(state_ref);
            }
        }
        #[cfg(test)]
        record_class_during_loop(class_exists(hinstance, &class_name));

        // SAFETY: MSG is plain-old data and all-zero is a valid bit pattern.
        let mut message: MSG = unsafe { std::mem::zeroed() };
        loop {
            if state_ref.done.get() {
                break;
            }
            let result = match next_get_message_result() {
                Some(result) => result,
                // SAFETY: message is a valid out-parameter; a null window
                // filter retrieves this thread's messages.
                None => unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) },
            };
            if result == 0 {
                // SAFETY: GetMessageW returned WM_QUIT and its exit code is
                // in wParam; re-post it so the host sees it.
                unsafe {
                    PostQuitMessage(message.wParam as i32);
                }
                break;
            }
            if result == -1 {
                internal_error = true;
                break;
            }
            // SAFETY: `hwnd` and `state_ref` stay live through the loop.
            let step = catch_unwind(AssertUnwindSafe(|| unsafe {
                dispatch_loop_message(hwnd, state_ref, &message)
            }));
            if step.is_err() {
                internal_error = true;
                break;
            }
        }
    }

    if internal_error {
        // SAFETY: hwnd is the dialog window or already destroyed; state and
        // guard outlive the call.
        unsafe {
            finish_internal_error(hwnd, state_ref, &mut guard);
        }
        drop(guard);
        drop(state_box.take());
        return DialogOutcome::Cancel;
    }

    let outcome = state_ref
        .outcome
        .borrow_mut()
        .take()
        .unwrap_or(DialogOutcome::Cancel);
    #[cfg(test)]
    if unsafe { IsWindow(hwnd) } != 0 {
        let status = state_ref.status.get();
        let text = if status.is_null() {
            String::new()
        } else {
            // SAFETY: the status control is a live child of hwnd.
            unsafe { window_text(status) }
        };
        record_status_text(text);
    }
    // SAFETY: hwnd is the dialog window or already destroyed; teardown
    // clears user data before destroying.
    unsafe {
        clear_user_data_and_destroy(hwnd);
    }
    // The window and every child are gone, so the shared font is no longer
    // selected into a live control.
    release_font(state_ref);
    guard.cleanup();
    drop(guard);
    drop(state_box.take());
    outcome
}

// SAFETY: hwnd is live or was destroyed by a handled message; state outlives
// the message loop.
unsafe fn dispatch_loop_message(hwnd: HWND, state: &DialogState<'_>, message: &MSG) {
    // Key and wheel messages go to the focused or hovered child, so handle
    // them here before dispatch to make them work from a field.
    if message.message == WM_KEYDOWN {
        match message.wParam {
            VK_ESCAPE => {
                let outcome = state.model.borrow().cancel();
                // SAFETY: hwnd is live and state outlives the loop.
                unsafe { finish(hwnd, state, outcome) };
                return;
            }
            VK_PRIOR => {
                let page = state.field_page.get();
                // SAFETY: hwnd is live and state outlives the loop.
                unsafe { scroll_by(hwnd, state, -page) };
                return;
            }
            VK_NEXT => {
                let page = state.field_page.get();
                // SAFETY: hwnd is live and state outlives the loop.
                unsafe { scroll_by(hwnd, state, page) };
                return;
            }
            _ => {}
        }
    }
    if message.message == WM_MOUSEWHEEL {
        let delta = (((message.wParam >> 16) & 0xffff) as i16) as i32;
        let step = -(delta / 120) * ROW_HEIGHT * 3;
        // SAFETY: hwnd is live and state outlives the loop.
        unsafe { scroll_by(hwnd, state, step) };
        return;
    }

    // SAFETY: message was filled by GetMessageW and hwnd is live; the
    // dialog keyboard handling moves focus among the WS_TABSTOP controls and
    // consumes the key it processes.
    if unsafe { IsDialogMessageW(hwnd, message) } != 0 {
        if !headless() {
            // SAFETY: state owns live controls; the focused control was just
            // changed.
            unsafe { reveal_focus(state) };
        }
        return;
    }

    // Enter activates the terminal action when the dialog keyboard handling
    // did not take it, so a focused button or an open dropdown is never
    // submitted twice.
    if message.message == WM_KEYDOWN && message.wParam == VK_RETURN {
        // SAFETY: hwnd is live and state outlives the loop.
        unsafe { submit(hwnd, state) };
        return;
    }

    // SAFETY: message was filled by GetMessageW and the dispatch target is
    // this thread's window whose user data is state.
    unsafe {
        TranslateMessage(message);
        DispatchMessageW(message);
    }

    #[cfg(test)]
    maybe_panic(TestPanic::LoopBody);
}

// SAFETY: hwnd is the dialog window or already destroyed; state outlives the
// call and guard owns the window and class cleanup.
unsafe fn finish_internal_error(
    hwnd: HWND,
    state: &DialogState<'_>,
    guard: &mut DialogWindowGuard,
) {
    state.panicked.set(true);
    state.done.set(true);
    state.model.borrow_mut().mark_internal_error();
    let text = {
        let model = state.model.borrow();
        test_status_display_text(&model)
    };
    let status = state.status.get();
    // SAFETY: a non-null status handle is a child of hwnd; IsWindow
    // validates it after a post-dispatch panic destroyed the window.
    let status_live = !status.is_null() && unsafe { IsWindow(status) } != 0;
    if status_live {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        // SAFETY: status is a live control and wide is NUL-terminated.
        unsafe {
            SetWindowTextW(status, wide.as_ptr());
        }
        #[cfg(test)]
        record_status_text(unsafe { window_text(status) });
    } else {
        #[cfg(test)]
        record_status_text(text);
    }
    // SAFETY: hwnd is live or already destroyed.
    unsafe {
        clear_user_data_and_destroy(hwnd);
    }
    release_font(state);
    guard.cleanup();
}

/// The system message font, or `DEFAULT_GUI_FONT` when the system metrics
/// are unavailable. The boolean marks the stock fallback, which must not
/// be deleted.
fn ui_font() -> (HFONT, bool) {
    // SAFETY: `NONCLIENTMETRICSW` is plain-old data and all-zero is valid.
    let mut metrics: NONCLIENTMETRICSW = unsafe { std::mem::zeroed() };
    metrics.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
    // SAFETY: the size field is set and `metrics` is a writable
    // out-parameter for `SPI_GETNONCLIENTMETRICS`.
    let loaded = unsafe {
        SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            &mut metrics as *mut NONCLIENTMETRICSW as *mut c_void,
            0,
        )
    };
    if loaded != 0 {
        // SAFETY: `lfMessageFont` was filled by the successful call and
        // `CreateFontIndirectW` only reads it.
        let font = unsafe { CreateFontIndirectW(&metrics.lfMessageFont) };
        if !font.is_null() {
            return (font, false);
        }
    }
    // SAFETY: `DEFAULT_GUI_FONT` is a process-owned stock object that
    // `GetStockObject` does not require the caller to delete.
    let stock = unsafe { GetStockObject(DEFAULT_GUI_FONT) };
    (stock, true)
}

/// Select the dialog font into one child control.
///
/// SAFETY: `control` is null or a live child window.
unsafe fn set_control_font(control: HWND, font: HFONT) {
    if !control.is_null() && !font.is_null() {
        // SAFETY: `control` is live and `font` outlives it; wParam carries
        // the handle and the non-zero lParam asks for a redraw.
        unsafe {
            SendMessageW(
                control,
                WM_SETFONT,
                font as usize,
                WM_SETFONT_REDRAW as isize,
            );
        }
    }
}

/// Delete the owned font once; the stock fallback is left to the system.
fn release_font(state: &DialogState<'_>) {
    let font = state.font.get();
    if !font.is_null() && !state.font_is_stock.get() {
        // SAFETY: the handle came from `CreateFontIndirectW` and is not
        // selected into any live control at this point.
        unsafe {
            DeleteObject(font);
        }
    }
    state.font.set(ptr::null_mut());
    state.font_is_stock.set(false);
}

/// Create the dialog font once if the caller has not already done so.
fn ensure_font(state: &DialogState<'_>) {
    if state.font.get().is_null() {
        let (font, is_stock) = ui_font();
        state.font.set(font);
        state.font_is_stock.set(is_stock);
    }
}

/// A memory DC with the dialog font selected, for measuring labels and
/// wrapped status text.
struct TextMeasure {
    hdc: HDC,
    old_font: HGDIOBJ,
    line_height: i32,
}

impl TextMeasure {
    /// SAFETY: `font` is a live font handle or null.
    unsafe fn new(font: HFONT) -> Self {
        // SAFETY: a null reference DC creates a memory DC compatible with
        // the screen.
        let hdc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
        if hdc.is_null() {
            return Self {
                hdc,
                old_font: ptr::null_mut(),
                line_height: 16,
            };
        }
        // SAFETY: `hdc` is a live DC and `font` is a live font or null.
        let old_font = unsafe { SelectObject(hdc, font as HGDIOBJ) };
        // SAFETY: `TEXTMETRICW` is plain-old data and all-zero is valid.
        let mut metrics: TEXTMETRICW = unsafe { std::mem::zeroed() };
        // SAFETY: `hdc` is live and `metrics` is a valid out-parameter.
        let ok = unsafe { GetTextMetricsW(hdc, &mut metrics) };
        let line_height = if ok != 0 { metrics.tmHeight.max(1) } else { 16 };
        Self {
            hdc,
            old_font,
            line_height,
        }
    }

    fn width(&self, text: &str) -> i32 {
        if self.hdc.is_null() {
            return text.chars().count() as i32 * 8;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: `SIZE` is plain-old data and all-zero is valid.
        let mut size: SIZE = unsafe { std::mem::zeroed() };
        // SAFETY: `self.hdc` is live, `wide` outlives the call, and `size`
        // is a valid out-parameter.
        let ok =
            unsafe { GetTextExtentPoint32W(self.hdc, wide.as_ptr(), wide.len() as i32, &mut size) };
        if ok != 0 { size.cx } else { 0 }
    }

    fn wrapped_height(&self, text: &str, width: i32) -> i32 {
        if text.is_empty() || width <= 0 {
            return 0;
        }
        if self.hdc.is_null() {
            return self.line_height;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: 0,
        };
        // SAFETY: `self.hdc` is live, `wide` outlives the call, and `rect`
        // is a valid in/out rectangle for `DT_CALCRECT`.
        unsafe {
            DrawTextW(
                self.hdc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut rect,
                DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
            );
        }
        (rect.bottom - rect.top).max(0)
    }
}

impl Drop for TextMeasure {
    fn drop(&mut self) {
        if !self.hdc.is_null() {
            // SAFETY: `self.hdc` is the memory DC created in `new` and
            // `self.old_font` is the object it replaced.
            unsafe {
                SelectObject(self.hdc, self.old_font);
                DeleteDC(self.hdc);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Layout {
    tabs_len: usize,
    tab_height: i32,
    page_top: i32,
    name_top: i32,
    field_top: i32,
    field_page: i32,
    label_column_width: i32,
    input_x: i32,
    input_width: i32,
    status_top: i32,
    status_height: i32,
    status_needed_height: i32,
    button_y: i32,
    client_height: i32,
    line_height: i32,
    max_status_height: i32,
    combo_item_height: i32,
}

fn clamp_status_height(needed: i32, line_height: i32, max_status_height: i32) -> i32 {
    // The status edit has a 1px border on each side; keep at least one
    // full line of client text visible even when the measured line height
    // is smaller than the shared control height.
    let minimum = CONTROL_HEIGHT.max(line_height + 2);
    needed
        .saturating_add(2)
        .max(minimum)
        .min(max_status_height.max(minimum))
}

fn compute_layout(
    state: &DialogState<'_>,
    width: i32,
    measure: &TextMeasure,
    combo_item_height: i32,
) -> Layout {
    let line_height = measure.line_height;
    let max_status_height = MAX_STATUS_LINES * line_height;
    let (tabs_len, name_present, test_text, labels) = {
        let model = state.model.borrow();
        let tabs = model.tabs();
        let active_fields = tabs
            .get(model.active_tab())
            .map(|tab| tab.fields.clone())
            .unwrap_or_default();
        let mut labels = Vec::new();
        if model.name_present() {
            labels.push("Data source name:".to_owned());
        }
        for field in &active_fields {
            if control_kind(field) != ControlKind::Checkbox {
                labels.push(field.label.clone());
            }
        }
        (
            tabs.len(),
            model.name_present(),
            test_status_display_text(&model),
            labels,
        )
    };
    let measured: Vec<i32> = labels.iter().map(|label| measure.width(label)).collect();
    let label_width = label_column_width(&measured);
    let input_x = MARGIN + label_width + LABEL_GAP;
    let input_width = (width - 2 * MARGIN - label_width - LABEL_GAP - SCROLL_WIDTH).max(0);
    let tab_height = if tabs_len > 1 { TAB_HEIGHT } else { 0 };
    let page_top = MARGIN + tab_height + if tab_height > 0 { MARGIN } else { 0 };
    let name_top = page_top;
    let field_top = if name_present {
        page_top + NAME_HEIGHT
    } else {
        page_top
    };
    let status_width = (width - 2 * MARGIN).max(0);
    let text_width = (status_width - 4).max(1);
    let status_needed_height = measure.wrapped_height(&test_text, text_width);
    let status_height = clamp_status_height(status_needed_height, line_height, max_status_height);
    let client_height = WINDOW_CLIENT_HEIGHT;
    let button_y = client_height - MARGIN - CONTROL_HEIGHT;
    let status_top = button_y - SECTION_GAP - status_height;
    // The field page fills the space between the fixed top rows and the
    // bottom-anchored status/button rows. Content taller than the page
    // scrolls; shorter content leaves the space empty.
    let field_page = (status_top - SECTION_GAP - field_top).max(0);
    Layout {
        tabs_len,
        tab_height,
        page_top,
        name_top,
        field_top,
        field_page,
        label_column_width: label_width,
        input_x,
        input_width,
        status_top,
        status_height,
        status_needed_height,
        button_y,
        client_height,
        line_height,
        max_status_height,
        combo_item_height,
    }
}

/// The tab control's display-rectangle insets relative to its window rect.
///
/// SAFETY: `tab` is a live tab control.
unsafe fn tab_insets(tab: HWND) -> (i32, i32, i32, i32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 100,
        bottom: 100,
    };
    // SAFETY: `tab` is live and `rect` is a valid in/out rectangle; wParam 0
    // converts a window rectangle to the display rectangle.
    unsafe {
        SendMessageW(tab, TCM_ADJUSTRECT, 0, &mut rect as *mut RECT as LPARAM);
    }
    if rect.left == 0 && rect.top == 0 && rect.right == 100 && rect.bottom == 100 {
        return (2, TAB_HEIGHT, 2, 2);
    }
    (
        rect.left.max(0),
        rect.top.max(0),
        (100 - rect.right).max(0),
        (100 - rect.bottom).max(0),
    )
}

/// SAFETY: `hwnd` is null or a live control window.
unsafe fn set_status_scrollable(hwnd: HWND, scrollable: bool) {
    if hwnd.is_null() {
        return;
    }
    // SAFETY: `hwnd` is a live window.
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    let new_style = if scrollable {
        style | WS_VSCROLL
    } else {
        style & !WS_VSCROLL
    };
    if new_style != style {
        // SAFETY: `hwnd` is a live window; the style change is applied with
        // a frame refresh.
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_STYLE, new_style as isize);
            SetWindowPos(
                hwnd,
                ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

fn initial_client_height() -> i32 {
    WINDOW_CLIENT_HEIGHT
}

// SAFETY: the caller passes a live window and a `state` that owns the
// model; every control created here is parented to that window.
unsafe fn init_ui(hwnd: HWND, state: &DialogState<'_>) {
    ensure_font(state);
    let font = state.font.get();

    let tabs = state.model.borrow().tabs();
    // SAFETY: `hwnd` is a live parent and the class/text are NUL-terminated.
    let tab = unsafe { child(hwnd, "SysTabControl32", "", WS_TABSTOP, TERMINAL_ID + 10) };
    state.tab.set(tab);
    for (index, tab_spec) in tabs.iter().enumerate() {
        let mut text: Vec<u16> = tab_spec.name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: `TCITEMW` is plain-old data and all-zero is valid.
        let mut item: windows_sys::Win32::UI::Controls::TCITEMW = unsafe { std::mem::zeroed() };
        item.mask = TCIF_TEXT;
        item.pszText = text.as_mut_ptr();
        item.cchTextMax = text.len() as i32;
        // SAFETY: `tab` is live, `item` points at `text`, and both outlive
        // the call.
        unsafe {
            SendMessageW(tab, TCM_INSERTITEMW, index, &item as *const _ as LPARAM);
        }
    }

    // SAFETY: `hwnd` is a live parent and the class is NUL-terminated.
    state
        .scroll
        .set(unsafe { child(hwnd, "SCROLLBAR", "", SBS_VERT, CANCEL_ID + 10) });

    let (name_present, name_editable, dsn) = {
        let model = state.model.borrow();
        (
            model.name_present(),
            model.name_editable(),
            model.dsn().to_owned(),
        )
    };
    if name_present {
        // SAFETY: `hwnd` is a live parent and the class/text are terminated.
        state.name_label.set(unsafe {
            child(
                hwnd,
                "STATIC",
                "Data source name:",
                SS_RIGHT | SS_CENTERIMAGE | SS_NOPREFIX,
                NAME_ID - 1,
            )
        });
        let read_only = !name_editable;
        let mut style = WS_BORDER | ES_AUTOHSCROLL | WS_TABSTOP;
        if read_only {
            style |= ES_READONLY;
        }
        // SAFETY: as above; `dsn` outlives the call.
        state
            .name_edit
            .set(unsafe { child(hwnd, "EDIT", &dsn, style, NAME_ID) });
        // SAFETY: the name edit is a live child window; the edit class
        // drops `WS_BORDER` at creation, so restore it explicitly.
        unsafe {
            ensure_style(state.name_edit.get(), WS_BORDER);
        }
        if read_only {
            // SAFETY: the name edit is a live child; disabling it grays it
            // so a read-only name does not look editable and tab navigation
            // skips it.
            unsafe {
                EnableWindow(state.name_edit.get(), 0);
            }
        }
    }

    let terminal_label = state.model.borrow().terminal_label();
    // SAFETY: `hwnd` is a live parent and the class/text are terminated.
    state.terminal.set(unsafe {
        child(
            hwnd,
            "BUTTON",
            terminal_label,
            BS_DEFPUSHBUTTON | WS_TABSTOP,
            TERMINAL_ID,
        )
    });
    // SAFETY: as above.
    state.cancel.set(unsafe {
        child(
            hwnd,
            "BUTTON",
            "Cancel",
            BS_PUSHBUTTON | WS_TABSTOP,
            CANCEL_ID,
        )
    });
    let test_visible = state.model.borrow().test_visible();
    if test_visible {
        // SAFETY: `hwnd` is a live parent and the class/text are terminated.
        state
            .test
            .set(unsafe { child(hwnd, "BUTTON", "Test", BS_PUSHBUTTON | WS_TABSTOP, TEST_ID) });
    }
    let status_text = {
        let model = state.model.borrow();
        test_status_display_text(&model)
    };
    // SAFETY: as above; the status area starts with the model's Idle text.
    state.status.set(unsafe {
        child(
            hwnd,
            "EDIT",
            &status_text,
            WS_BORDER | ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL,
            STATUS_ID,
        )
    });
    // SAFETY: the status edit is a live child window; the edit class drops
    // `WS_BORDER` at creation, so restore it explicitly.
    unsafe {
        ensure_style(state.status.get(), WS_BORDER);
    }

    // SAFETY: every listed handle is a live child of `hwnd` or null.
    unsafe {
        for control in [
            state.tab.get(),
            state.scroll.get(),
            state.name_label.get(),
            state.name_edit.get(),
            state.terminal.get(),
            state.cancel.get(),
            state.test.get(),
            state.status.get(),
        ] {
            set_control_font(control, font);
        }
    }

    // SAFETY: `hwnd` and `state` are the live pair passed by the caller.
    unsafe {
        rebuild_fields(hwnd, state);
        relayout(hwnd, state);
    }
    #[cfg(test)]
    maybe_panic(TestPanic::InitUi);
}

/// Create the input control for one field.
///
/// SAFETY: `hwnd` is a live parent window; the returned handle is a live
/// child of it.
unsafe fn create_field_input(hwnd: HWND, field: &DialogField, kind: ControlKind, id: i32) -> HWND {
    match kind {
        ControlKind::Checkbox => {
            // SAFETY: `hwnd` is a live parent and the class/text are
            // terminated; the checkbox carries its own label.
            let input = unsafe {
                child(
                    hwnd,
                    "BUTTON",
                    &field.label,
                    BS_AUTOCHECKBOX | WS_TABSTOP,
                    id,
                )
            };
            // SAFETY: `input` is the live button just created.
            unsafe {
                SendMessageW(
                    input,
                    BM_SETCHECK,
                    if field.checked { BST_CHECKED } else { 0 },
                    0,
                );
            }
            input
        }
        ControlKind::Dropdown => {
            // SAFETY: `hwnd` is a live parent and the class is terminated.
            let input = unsafe {
                child(
                    hwnd,
                    "COMBOBOX",
                    "",
                    CBS_DROPDOWNLIST | CBS_HASSTRINGS | WS_BORDER | WS_TABSTOP,
                    id,
                )
            };
            // SAFETY: `input` is a live child window; restore the border if
            // the combo class dropped it at creation.
            unsafe {
                ensure_style(input, WS_BORDER);
            }
            for choice in &field.choices {
                let mut text: Vec<u16> = choice.encode_utf16().chain(Some(0)).collect();
                // SAFETY: `input` is live and `text` outlives the call.
                unsafe {
                    SendMessageW(input, CB_ADDSTRING, 0, text.as_mut_ptr() as LPARAM);
                }
            }
            let selected = field
                .choices
                .iter()
                .position(|choice| choice == &field.text)
                .map(|position| position as isize)
                .unwrap_or(-1);
            // SAFETY: `input` is the live combo box.
            unsafe {
                SendMessageW(input, CB_SETCURSEL, selected as usize, 0);
            }
            input
        }
        ControlKind::Number | ControlKind::Password | ControlKind::Text => {
            // SAFETY: `hwnd` is a live parent and the class/text are
            // terminated.
            let input = unsafe {
                child(
                    hwnd,
                    "EDIT",
                    &field.text,
                    control_style(kind) | WS_TABSTOP,
                    id,
                )
            };
            // SAFETY: `input` is a live child window; the edit class drops
            // `WS_BORDER` at creation, so restore it explicitly.
            unsafe {
                ensure_style(input, WS_BORDER);
            }
            input
        }
    }
}

// SAFETY: the caller passes a live window and a `state` whose control
// handles are either live children of it or null.
unsafe fn rebuild_fields(hwnd: HWND, state: &DialogState<'_>) {
    let old_controls = std::mem::take(&mut *state.controls.borrow_mut());
    for control in old_controls {
        // SAFETY: each handle was created by `child` and is destroyed once.
        unsafe {
            destroy(control.label);
            destroy(control.input);
        }
    }

    let active_fields = {
        let model = state.model.borrow();
        let tabs = model.tabs();
        tabs.get(model.active_tab()).map(|tab| tab.fields.clone())
    };
    let Some(fields) = active_fields else {
        return;
    };
    let font = state.font.get();
    for (index, field) in fields.iter().enumerate() {
        let id = FIELD_ID_BASE + index as i32;
        let kind = control_kind(field);
        let label = if kind == ControlKind::Checkbox {
            ptr::null_mut()
        } else {
            // SAFETY: `hwnd` is a live parent and the class/text are
            // terminated.
            unsafe {
                child(
                    hwnd,
                    "STATIC",
                    &field.label,
                    SS_RIGHT | SS_CENTERIMAGE | SS_NOPREFIX,
                    id + 1000,
                )
            }
        };
        // SAFETY: `hwnd` is a live parent window.
        let input = unsafe { create_field_input(hwnd, field, kind, id) };
        // SAFETY: the label and input are live children of the dialog
        // window, and the font outlives both.
        unsafe {
            set_control_font(label, font);
            set_control_font(input, font);
        }
        if kind == ControlKind::Dropdown {
            // SAFETY: `input` is the live combo box; wParam -1 sets the
            // selection field height after the font is applied.
            unsafe {
                SendMessageW(
                    input,
                    CB_SETITEMHEIGHT,
                    usize::MAX,
                    COMBO_SELECTION_HEIGHT as isize,
                );
            }
        }
        if field.disabled {
            // SAFETY: the label and input are live children of the dialog
            // window; disabling them grays them and skips them in tab
            // navigation.
            unsafe {
                EnableWindow(label, 0);
                EnableWindow(input, 0);
            }
        }
        state.controls.borrow_mut().push(Control {
            id,
            key: field.key.clone(),
            kind,
            choices: field.choices.clone(),
            disabled: field.disabled,
            label,
            input,
        });
    }
    // SAFETY: `hwnd` is live and `state` owns the new controls.
    unsafe {
        relayout(hwnd, state);
    }
}

/// Measure the combo item height with the dialog font.
///
/// SAFETY: the controls are live children of the dialog window.
unsafe fn measure_item_heights(controls: &[Control], fallback: i32) -> i32 {
    controls
        .iter()
        .find(|control| control.kind == ControlKind::Dropdown)
        .map(|control| {
            // SAFETY: the combo box is a live child of the dialog window.
            let height = unsafe { SendMessageW(control.input, CB_GETITEMHEIGHT, 0, 0) } as i32;
            if height > 0 { height } else { fallback }
        })
        .unwrap_or(fallback)
}

fn store_layout(state: &DialogState<'_>, layout: &Layout) {
    state.field_top.set(layout.field_top);
    state.field_page.set(layout.field_page);
    state.input_width.set(layout.input_width);
    state.input_x.set(layout.input_x);
    state.label_column_width.set(layout.label_column_width);
    state.page_top.set(layout.page_top);
    state.tab_height.set(layout.tab_height);
    state.status_top.set(layout.status_top);
    state.status_height.set(layout.status_height);
    state.button_y.set(layout.button_y);
    state.line_height.set(layout.line_height);
    state.max_status_height.set(layout.max_status_height);
    state.combo_item_height.set(layout.combo_item_height);
}

/// Resize the dialog window so its client area is `width` by `client_height`.
///
/// SAFETY: `hwnd` is a live window.
unsafe fn resize_to_client_height(hwnd: HWND, width: i32, client_height: i32) {
    // SAFETY: `hwnd` is live; the style queries and rect calls are valid.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let exstyle = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let mut desired = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: client_height,
        };
        AdjustWindowRectEx(&mut desired, style, 0, exstyle);
        let desired_width = desired.right - desired.left;
        let desired_height = desired.bottom - desired.top;
        let mut current: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut current);
        if current.right - current.left != desired_width
            || current.bottom - current.top != desired_height
        {
            SetWindowPos(
                hwnd,
                ptr::null_mut(),
                0,
                0,
                desired_width,
                desired_height,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

/// Show and place the tab control: hidden for a single group, enclosing the
/// page area for multiple groups.
///
/// SAFETY: `tab` is a live child of the dialog window.
unsafe fn layout_tab(tab: HWND, width: i32, layout: &Layout) {
    if layout.tabs_len > 1 {
        show_window(tab, SW_SHOW);
        // SAFETY: `tab` is a live child of the dialog window.
        let (inset_left, inset_top, inset_right, inset_bottom) = unsafe { tab_insets(tab) };
        let tab_top = MARGIN.min(layout.page_top - inset_top);
        let tab_left = MARGIN - inset_left;
        let tab_right = width - MARGIN + inset_right;
        let tab_bottom = layout.field_top + layout.field_page + inset_bottom;
        // SAFETY: `tab` is a live child of the dialog window.
        unsafe {
            MoveWindow(
                tab,
                tab_left,
                tab_top,
                (tab_right - tab_left).max(0),
                (tab_bottom - tab_top).max(0),
                1,
            );
        }
    } else {
        show_window(tab, SW_HIDE);
    }
}

/// Place the Test, terminal, and Cancel buttons in the bottom row.
///
/// SAFETY: the button handles are live children of the dialog window or null.
unsafe fn layout_buttons(width: i32, button_y: i32, test: HWND, terminal: HWND, cancel: HWND) {
    // SAFETY: the buttons are live children of the dialog window (the test
    // control may be null).
    unsafe {
        if !test.is_null() {
            MoveWindow(test, width - MARGIN - 300, button_y, 90, CONTROL_HEIGHT, 1);
        }
        MoveWindow(
            terminal,
            width - MARGIN - 200,
            button_y,
            90,
            CONTROL_HEIGHT,
            1,
        );
        MoveWindow(
            cancel,
            width - MARGIN - 100,
            button_y,
            90,
            CONTROL_HEIGHT,
            1,
        );
    }
}

// SAFETY: the caller passes a live window and a `state` whose child
// handles are live or null.
unsafe fn relayout(hwnd: HWND, state: &DialogState<'_>) {
    // SAFETY: `RECT` is plain-old data and zero is a valid bit pattern.
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: `hwnd` is live and `rect` is a valid out-parameter.
    unsafe {
        GetClientRect(hwnd, &mut rect);
    }
    let width = (rect.right - rect.left).max(0);
    let tab = state.tab.get();
    let scroll = state.scroll.get();
    let name_label = state.name_label.get();
    let name_edit = state.name_edit.get();
    let status = state.status.get();
    let test = state.test.get();
    let terminal = state.terminal.get();
    let cancel = state.cancel.get();
    let controls = state.controls.borrow().clone();

    ensure_font(state);
    // SAFETY: the font is live or null.
    let measure = unsafe { TextMeasure::new(state.font.get()) };
    let fallback_item_height = measure.line_height + 2;
    // SAFETY: the controls are live children of the dialog window.
    let combo_item_height = unsafe { measure_item_heights(&controls, fallback_item_height) };
    let layout = compute_layout(state, width, &measure, combo_item_height);
    store_layout(state, &layout);

    // SAFETY: `hwnd` is live.
    unsafe {
        resize_to_client_height(hwnd, width, layout.client_height);
    }

    // SAFETY: `tab` is a live child of `hwnd`.
    unsafe {
        layout_tab(tab, width, &layout);
    }

    // SAFETY: the scrollbar is a live child of `hwnd`.
    unsafe {
        MoveWindow(
            scroll,
            width - MARGIN - SCROLL_WIDTH,
            layout.field_top,
            SCROLL_WIDTH,
            layout.field_page,
            1,
        );
    }

    if !name_edit.is_null() {
        // SAFETY: the name label/edit are live children of `hwnd`.
        unsafe {
            MoveWindow(
                name_label,
                MARGIN,
                layout.name_top,
                layout.label_column_width,
                CONTROL_HEIGHT,
                1,
            );
            MoveWindow(
                name_edit,
                layout.input_x,
                layout.name_top,
                layout.input_width,
                CONTROL_HEIGHT,
                1,
            );
        }
    }

    if !status.is_null() {
        // SAFETY: the status control is a live child of `hwnd`.
        unsafe {
            MoveWindow(
                status,
                MARGIN,
                layout.status_top,
                (width - 2 * MARGIN).max(0),
                layout.status_height,
                1,
            );
            set_status_scrollable(
                status,
                layout.status_needed_height > layout.max_status_height,
            );
        }
    }

    // SAFETY: the buttons are live children of `hwnd` (test may be null).
    unsafe {
        layout_buttons(width, layout.button_y, test, terminal, cancel);
    }

    // SAFETY: `controls` are the field controls parented to `hwnd`.
    unsafe {
        layout_controls(state, &controls);
    }
}

fn show_window(hwnd: HWND, command: i32) {
    if hwnd.is_null() {
        return;
    }
    // SAFETY: hwnd is a live window.
    unsafe {
        ShowWindow(hwnd, command);
    }
}

// SAFETY: `controls` are live control handles parented to the caller's
// window; no handle is used after destruction.
unsafe fn layout_controls(state: &DialogState<'_>, controls: &[Control]) {
    let (rows, content) = state.model.borrow().layout();
    let offset = state.model.borrow().scroll_offset();
    let field_top = state.field_top.get();
    let page = state.field_page.get();
    let input_x = state.input_x.get();
    let input_width = state.input_width.get();
    let label_width = state.label_column_width.get();
    let combo_height = CONTROL_HEIGHT + COMBO_VISIBLE_ITEMS * state.combo_item_height.get();

    for (index, control) in controls.iter().enumerate() {
        let Some((_, y, height)) = rows.get(index) else {
            continue;
        };
        let row_top = field_top + y - offset;
        let visible = row_top >= field_top && row_top + height <= field_top + page;
        show_window(control.label, SW_SHOW);
        show_window(control.input, SW_SHOW);
        let control_y = if visible { row_top } else { OFFSCREEN_Y };
        let input_height = if control.kind == ControlKind::Dropdown {
            combo_height
        } else {
            CONTROL_HEIGHT
        };
        // SAFETY: each handle is a live control owned by `state`.
        unsafe {
            MoveWindow(
                control.input,
                input_x,
                control_y,
                input_width,
                input_height,
                1,
            );
            let label_height = if control.kind == ControlKind::Dropdown {
                // Resizing the combo resets the selection field height to
                // the font height, so restore the height that makes the
                // closed combo match CONTROL_HEIGHT.
                SendMessageW(
                    control.input,
                    CB_SETITEMHEIGHT,
                    usize::MAX,
                    COMBO_SELECTION_HEIGHT as isize,
                );
                // Read the closed combo height back so the label is
                // vertically centered against the visible combo even if
                // the frame differs from COMBO_FRAME_HEIGHT.
                let mut rect: RECT = std::mem::zeroed();
                GetWindowRect(control.input, &mut rect);
                (rect.bottom - rect.top).max(CONTROL_HEIGHT)
            } else {
                CONTROL_HEIGHT
            };
            if !control.label.is_null() {
                MoveWindow(
                    control.label,
                    MARGIN,
                    control_y,
                    label_width,
                    label_height,
                    1,
                );
            }
        }
    }

    let max = (content - page).clamp(0, 0x7fff);
    let scroll = state.scroll.get();
    if !scroll.is_null() {
        // SAFETY: `scroll` is the live scrollbar control; the SBM messages
        // take plain integers and `SBM_SETPOS` positions it.
        unsafe {
            SendMessageW(scroll, SBM_SETRANGE, 0, max as isize);
            SendMessageW(scroll, SBM_SETPOS, offset.clamp(0, max) as usize, 1);
        }
        show_window(scroll, if max > 0 { SW_SHOW } else { SW_HIDE });
    }
}

// SAFETY: `parent` is a live window; `class` and `text` are Rust strings
// converted to NUL-terminated UTF-16 for the call.
unsafe fn child(parent: HWND, class: &str, text: &str, style: u32, id: i32) -> HWND {
    let Some(hinstance) = dialog_module_handle() else {
        return ptr::null_mut();
    };
    let class: Vec<u16> = class.encode_utf16().chain(Some(0)).collect();
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    // SAFETY: both buffers are NUL-terminated and outlive the call; the id
    // is passed as the control's menu handle per the Win32 ABI.
    unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            text.as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            10,
            10,
            parent,
            id as usize as *mut c_void,
            hinstance,
            ptr::null(),
        )
    }
}

// SAFETY: `hwnd` is a live window; `bits` are window style bits.
unsafe fn ensure_style(hwnd: HWND, bits: u32) {
    // SAFETY: `hwnd` is live and the style is read and written on the same
    // window.
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        if current & bits != bits {
            SetWindowLongPtrW(hwnd, GWL_STYLE, (current | bits) as isize);
        }
    }
}

// SAFETY: `hwnd` is null or a live window owned by the dialog.
unsafe fn destroy(hwnd: HWND) {
    if !hwnd.is_null() {
        // SAFETY: the non-null handle is a live child window.
        unsafe {
            DestroyWindow(hwnd);
        }
    }
}

// SAFETY: Win32 calls this with a live window and the message arguments
// documented for it; the window's user data is a live `DialogState`.
unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: `hwnd` is the live window Win32 is calling for.
    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const DialogState<'_>;
    if state_ptr.is_null() {
        // SAFETY: no dialog state is attached, so the default handler owns
        // the message.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }
    // SAFETY: the user data was set to a live `DialogState` that outlives
    // this window; messages for this window are handled on its thread.
    let state = unsafe { &*state_ptr };
    // SAFETY: `hwnd` is the window being called and `state` outlives it.
    let dispatched = catch_unwind(AssertUnwindSafe(|| unsafe {
        dispatch_message(hwnd, state, message, wparam, lparam)
    }));
    match dispatched {
        Ok(result) => result,
        Err(_) => {
            state.panicked.set(true);
            state.done.set(true);
            // The panic path may not borrow any RefCell: a panic raised
            // while a handler held a borrow must not double-panic.
            // SAFETY: hwnd is the window being called; IsWindow validates it.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                if IsWindow(hwnd) != 0 {
                    DestroyWindow(hwnd);
                }
            }
            0
        }
    }
}

// SAFETY: `hwnd` is live and `state` owns its controls; the message
// arguments are the documented Win32 ones.
unsafe fn dispatch_message(
    hwnd: HWND,
    state: &DialogState<'_>,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_COMMAND => {
            // SAFETY: `hwnd` is live and `state` owns its controls.
            unsafe {
                handle_command(hwnd, state, wparam);
            }
            0
        }
        WM_NOTIFY => {
            let header = lparam as *const windows_sys::Win32::UI::Controls::NMHDR;
            // SAFETY: a `WM_NOTIFY` lParam points at an `NMHDR` owned by the
            // sending control; null is checked first.
            if !header.is_null() && unsafe { (*header).code } == TCN_SELCHANGE {
                // SAFETY: `state` owns the live controls and model.
                unsafe {
                    sync_all(state);
                }
                let tab = state.tab.get();
                // SAFETY: the tab control is a live child of `hwnd`.
                let selected = unsafe { SendMessageW(tab, TCM_GETCURSEL, 0, 0) } as usize;
                state.model.borrow_mut().select_tab(selected);
                // SAFETY: `hwnd` is live and `state` owns the child handles.
                unsafe {
                    rebuild_fields(hwnd, state);
                }
            }
            0
        }
        WM_VSCROLL => {
            // SAFETY: `hwnd` is live and `state` owns its controls.
            unsafe {
                handle_vscroll(hwnd, state, wparam);
            }
            0
        }
        WM_SIZE => {
            // SAFETY: `hwnd` is live and `state` owns its controls.
            unsafe {
                relayout(hwnd, state);
            }
            0
        }
        WM_CTLCOLORSTATIC => {
            // SAFETY: `hwnd` is live, `state` owns the controls, and the
            // message carries a live DC and control handle.
            unsafe { handle_control_color(hwnd, state, wparam, lparam, false) }
        }
        WM_CTLCOLORBTN => {
            // SAFETY: `hwnd` is live, `state` owns the controls, and the
            // message carries a live DC and control handle.
            unsafe { handle_control_color(hwnd, state, wparam, lparam, true) }
        }
        WM_CLOSE => {
            let outcome = {
                let model = state.model.borrow();
                #[cfg(test)]
                maybe_panic(TestPanic::WindowProc);
                model.cancel()
            };
            // SAFETY: `hwnd` is live and `state` outlives the window.
            unsafe {
                finish(hwnd, state, outcome);
            }
            0
        }
        WM_DESTROY => {
            state.done.set(true);
            0
        }
        // SAFETY: unhandled messages belong to the default handler.
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

/// Paint a static label, status area, or checkbox on the dialog background
/// with legible enabled/disabled text.
///
/// SAFETY: `hwnd` is live, `state` owns the dialog's controls, `wparam` is
/// a live device context, and `lparam` is the control handle the message
/// was sent for.
unsafe fn handle_control_color(
    hwnd: HWND,
    state: &DialogState<'_>,
    wparam: WPARAM,
    lparam: LPARAM,
    button: bool,
) -> LRESULT {
    let control = lparam as HWND;
    if button {
        // SAFETY: `control` is the live button handle from the message.
        let style = unsafe { GetWindowLongPtrW(control, GWL_STYLE) } as u32;
        let kind = style & BS_TYPEMASK;
        if kind != BS_CHECKBOX
            && kind != BS_AUTOCHECKBOX
            && kind != BS_3STATE
            && kind != BS_AUTO3STATE
        {
            // SAFETY: push buttons keep the default button painting.
            return unsafe { DefWindowProcW(hwnd, WM_CTLCOLORBTN, wparam, lparam) };
        }
    }
    let hdc = wparam as HDC;
    // SAFETY: `hdc` is the live device context from the message and
    // `control` is the live control handle.
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        let enabled = IsWindowEnabled(control) != 0;
        let color = GetSysColor(if enabled {
            COLOR_WINDOWTEXT
        } else {
            COLOR_GRAYTEXT
        });
        SetTextColor(hdc, color);
        let status_edit = control == state.status.get();
        let background = if status_edit {
            COLOR_WINDOW
        } else {
            COLOR_BTNFACE
        };
        GetSysColorBrush(background) as LRESULT
    }
}

// SAFETY: `hwnd` is live and `state` owns the controls the command came
// from.
unsafe fn handle_command(hwnd: HWND, state: &DialogState<'_>, wparam: WPARAM) {
    #[cfg(test)]
    {
        let model = state.model.borrow();
        maybe_panic(TestPanic::WindowProc);
        drop(model);
    }
    let id = (wparam & 0xffff) as i32;
    let notification = ((wparam >> 16) & 0xffff) as u32;
    match id {
        TERMINAL_ID => {
            if notification == BN_CLICKED {
                // SAFETY: `hwnd` is live and `state` owns the controls.
                unsafe {
                    submit(hwnd, state);
                }
            }
        }
        CANCEL_ID => {
            if notification == BN_CLICKED {
                let outcome = state.model.borrow().cancel();
                // SAFETY: `hwnd` is live and `state` outlives the window.
                unsafe {
                    finish(hwnd, state, outcome);
                }
            }
        }
        TEST_ID => {
            if notification == BN_CLICKED {
                // SAFETY: `hwnd` is live and `state` owns the controls.
                unsafe {
                    test_connection(hwnd, state);
                }
            }
        }
        NAME_ID => {
            if notification == EN_CHANGE {
                let name_edit = state.name_edit.get();
                // SAFETY: the name edit is a live child of `hwnd`.
                let text = unsafe { window_text(name_edit) };
                state.model.borrow_mut().set_dsn(&text);
            }
        }
        _ => {
            let index = state
                .controls
                .borrow()
                .iter()
                .position(|control| control.id == id);
            if let Some(index) = index {
                let key = {
                    let controls = state.controls.borrow();
                    controls.get(index).map(|control| control.key.clone())
                };
                let Some(key) = key else {
                    return;
                };
                let is_auth = state.model.borrow().is_auth_key(&key);
                let before = state.model.borrow().auth_type().to_owned();
                // SAFETY: the indexed control is live and owned by `state`.
                unsafe {
                    sync_control(state, index);
                }
                if is_auth {
                    let after = state.model.borrow().auth_type().to_owned();
                    if after != before {
                        // SAFETY: `hwnd` is live and `state` owns the
                        // controls; rebuilding replaces them with the
                        // fields the new authentication type shows.
                        unsafe {
                            rebuild_fields(hwnd, state);
                            focus_auth_control(state);
                        }
                    }
                }
            }
        }
    }
}

// SAFETY: `hwnd` is live and `state` owns its controls and model.
unsafe fn submit(hwnd: HWND, state: &DialogState<'_>) {
    // SAFETY: the controls are live children of `hwnd`.
    unsafe {
        sync_all(state);
    }
    let outcome = state.model.borrow_mut().try_submit();
    match outcome {
        // SAFETY: `hwnd` is live and `state` outlives the window.
        Some(outcome) => unsafe {
            finish(hwnd, state, outcome);
        },
        None => {
            let text = {
                let model = state.model.borrow();
                model
                    .problems()
                    .iter()
                    .map(|problem| problem.message.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            // SAFETY: `hwnd` is the owning window.
            unsafe {
                show_message(hwnd, &text);
            }
        }
    }
}

// SAFETY: `hwnd` is the owning window; no state borrow is held here, so the
// message box (or a test hook) may re-enter `window_proc`.
unsafe fn show_message(hwnd: HWND, text: &str) {
    #[cfg(test)]
    {
        let hook = SHOW_MESSAGE_HOOK.with(|slot| slot.borrow_mut().take());
        if let Some(hook) = hook {
            hook(text);
            return;
        }
    }
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let caption: Vec<u16> = "Invalid setup values\0".encode_utf16().collect();
    // SAFETY: both strings are NUL-terminated and outlive the call; `hwnd`
    // is the owning window.
    unsafe {
        MessageBoxW(
            hwnd,
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}

// SAFETY: `hwnd` is live and `state` owns the live controls and model. The
// injected tester allocates and frees its own handles; the dialog holds no
// handle or registry lock across the call.
unsafe fn test_connection(hwnd: HWND, state: &DialogState<'_>) {
    // SAFETY: the controls are live children of the dialog window.
    unsafe {
        sync_all(state);
    }
    state.test_connection();
    // SAFETY: `hwnd` is live and the status area is a live child of it.
    unsafe {
        show_test_status(hwnd, state);
    }
}

/// Render the inline Test status and any validation problems.
///
/// SAFETY: `hwnd` is live and `state.status` is a live control of it.
unsafe fn show_test_status(hwnd: HWND, state: &DialogState<'_>) {
    let text = {
        let model = state.model.borrow();
        test_status_display_text(&model)
    };
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let status = state.status.get();
    // SAFETY: the buffer is NUL-terminated and outlives the call; the
    // status control is live.
    unsafe {
        SetWindowTextW(status, text.as_ptr());
        relayout(hwnd, state);
    }
}

// SAFETY: every control handle in `state` is live and owned by the dialog.
unsafe fn sync_all(state: &DialogState<'_>) {
    let count = state.controls.borrow().len();
    for index in 0..count {
        // SAFETY: the indexed control is live and owned by `state`.
        unsafe {
            sync_control(state, index);
        }
    }
    let name_edit = state.name_edit.get();
    if !name_edit.is_null() {
        // SAFETY: the name edit is a live child window.
        let text = unsafe { window_text(name_edit) };
        state.model.borrow_mut().set_dsn(&text);
    }
}

/// Move focus to the authentication dropdown after a rebuild.
fn focus_auth_control(state: &DialogState<'_>) {
    let input = {
        let controls = state.controls.borrow();
        let model = state.model.borrow();
        controls
            .iter()
            .find(|control| model.is_auth_key(&control.key))
            .map(|control| control.input)
    };
    if let Some(input) = input {
        // SAFETY: the input is a live child of the dialog window.
        unsafe {
            SetFocus(input);
        }
    }
}

// SAFETY: `index` addresses a control owned by `state`, whose handle is
// live.
unsafe fn sync_control(state: &DialogState<'_>, index: usize) {
    let (key, kind, choices, input) = {
        let controls = state.controls.borrow();
        let Some(control) = controls.get(index) else {
            return;
        };
        (
            control.key.clone(),
            control.kind,
            control.choices.clone(),
            control.input,
        )
    };
    match kind {
        ControlKind::Checkbox => {
            // SAFETY: `input` is the live checkbox control.
            let checked = unsafe { SendMessageW(input, BM_GETCHECK, 0, 0) } == BST_CHECKED as isize;
            state.model.borrow_mut().set_checked(&key, checked);
        }
        ControlKind::Dropdown => {
            // SAFETY: `input` is the live combo box control.
            let selected = unsafe { SendMessageW(input, CB_GETCURSEL, 0, 0) };
            if selected >= 0
                && let Some(choice) = choices.get(selected as usize)
            {
                state.model.borrow_mut().set_choice(&key, choice);
            }
        }
        _ => {
            // SAFETY: `input` is the live edit control.
            let text = unsafe { window_text(input) };
            state.model.borrow_mut().set_text(&key, &text);
        }
    }
}

// SAFETY: `hwnd` is live and `state` owns its controls.
unsafe fn handle_vscroll(hwnd: HWND, state: &DialogState<'_>, wparam: WPARAM) {
    let code = wparam & 0xffff;
    let page = state.field_page.get();
    match code {
        // SAFETY: `hwnd` is live and `state` outlives the call.
        SB_LINEUP => unsafe { scroll_by(hwnd, state, -ROW_HEIGHT) },
        // SAFETY: as above.
        SB_LINEDOWN => unsafe { scroll_by(hwnd, state, ROW_HEIGHT) },
        // SAFETY: as above.
        SB_PAGEUP => unsafe { scroll_by(hwnd, state, -page) },
        // SAFETY: as above.
        SB_PAGEDOWN => unsafe { scroll_by(hwnd, state, page) },
        // SAFETY: as above.
        SB_TOP => unsafe { set_offset(hwnd, state, 0) },
        // SAFETY: as above; the model clamps the maximum.
        SB_BOTTOM => unsafe { set_offset(hwnd, state, i32::MAX) },
        SB_THUMBPOSITION | SB_THUMBTRACK => {
            let position = (((wparam >> 16) & 0xffff) as i16) as i32;
            // SAFETY: `hwnd` is live and `state` outlives the call.
            unsafe { set_offset(hwnd, state, position) };
        }
        _ => {}
    }
}

// SAFETY: `state` owns live controls and its model's offset is clamped.
unsafe fn scroll_by(_hwnd: HWND, state: &DialogState<'_>, delta: i32) {
    let content = state.model.borrow().layout().1;
    let page = state.field_page.get();
    state.model.borrow_mut().scroll_by(delta, content, page);
    let controls = state.controls.borrow().clone();
    // SAFETY: `state` owns live controls, repositioned from the new offset.
    unsafe {
        layout_controls(state, &controls);
        refocus_off_page_field(state);
    }
}

// SAFETY: `state` owns live controls and its model's offset is clamped.
unsafe fn set_offset(_hwnd: HWND, state: &DialogState<'_>, offset: i32) {
    let content = state.model.borrow().layout().1;
    let page = state.field_page.get();
    state
        .model
        .borrow_mut()
        .set_scroll_offset(offset, content, page);
    let controls = state.controls.borrow().clone();
    // SAFETY: `state` owns live controls, repositioned from the new offset.
    unsafe {
        layout_controls(state, &controls);
        refocus_off_page_field(state);
    }
}

/// Focus the first enabled field input on the active tab; otherwise the
/// name edit when it is editable; otherwise the terminal button. Disabled
/// controls are skipped.
///
/// SAFETY: every handle used is a live control or null, and `state`
/// outlives the call.
unsafe fn focus_initial(state: &DialogState<'_>) {
    if headless() {
        return;
    }
    let input = state
        .controls
        .borrow()
        .iter()
        .find(|control| !control.disabled)
        .map(|control| control.input);
    if let Some(input) = input {
        // SAFETY: the input is a live child of the dialog window.
        unsafe { SetFocus(input) };
        return;
    }
    let name_edit = state.name_edit.get();
    if !name_edit.is_null() && state.model.borrow().name_editable() {
        // SAFETY: the name edit is a live child of the dialog window.
        unsafe { SetFocus(name_edit) };
        return;
    }
    let terminal = state.terminal.get();
    // SAFETY: the terminal button is a live child of the dialog window.
    unsafe { SetFocus(terminal) };
}

/// Scroll the active tab so the focused field row is inside the viewport.
/// A button, the name edit, or any other non-field control needs no field
/// scroll.
///
/// SAFETY: `state` owns live controls, and `GetFocus` returns this thread's
/// focused window or null.
unsafe fn reveal_focus(state: &DialogState<'_>) {
    if headless() {
        return;
    }
    // SAFETY: GetFocus returns this thread's focused window or null.
    let focused = unsafe { GetFocus() };
    let index = state
        .controls
        .borrow()
        .iter()
        .position(|control| control.input == focused);
    let Some(index) = index else {
        return;
    };
    let (rows, scroll_offset) = {
        let model = state.model.borrow();
        (model.layout().0, model.scroll_offset())
    };
    let Some((_, y, height)) = rows.get(index) else {
        return;
    };
    let page = state.field_page.get();
    if page <= 0 {
        return;
    }
    let field_top = state.field_top.get();
    let top = field_top + y - scroll_offset;
    let bottom = top + height;
    let delta = if top < field_top {
        top - field_top
    } else if bottom > field_top + page {
        bottom - (field_top + page)
    } else {
        return;
    };
    // SAFETY: `state` owns live controls, repositioned from the new offset.
    unsafe {
        scroll_by(ptr::null_mut(), state, delta);
    }
}

/// Move focus to the terminal button when manual scrolling parks the focused
/// field input outside the viewport, so the keyboard does not drive an
/// off-page control. `reveal_focus` scrolls the focused row into view first,
/// so its own scroll leaves the field focused.
///
/// SAFETY: `state` owns live controls, and `GetFocus` returns this thread's
/// focused window or null.
unsafe fn refocus_off_page_field(state: &DialogState<'_>) {
    if headless() {
        return;
    }
    // SAFETY: GetFocus returns this thread's focused window or null.
    let focused = unsafe { GetFocus() };
    let index = state
        .controls
        .borrow()
        .iter()
        .position(|control| control.input == focused);
    let Some(index) = index else {
        return;
    };
    let (rows, scroll_offset) = {
        let model = state.model.borrow();
        (model.layout().0, model.scroll_offset())
    };
    let Some((_, y, height)) = rows.get(index) else {
        return;
    };
    let field_top = state.field_top.get();
    let row_top = field_top + y - scroll_offset;
    let visible = row_top >= field_top && row_top + height <= field_top + state.field_page.get();
    if !visible {
        let terminal = state.terminal.get();
        // SAFETY: the terminal button is a live child of the dialog window.
        unsafe { SetFocus(terminal) };
    }
}

// SAFETY: `hwnd` is the dialog window and `state` outlives it.
unsafe fn finish(hwnd: HWND, state: &DialogState<'_>, outcome: DialogOutcome) {
    state.outcome.replace(Some(outcome));
    state.done.set(true);
    // SAFETY: clearing user data before DestroyWindow makes a re-entrant
    // WM_DESTROY see a null state.
    unsafe {
        clear_user_data_and_destroy(hwnd);
    }
}

// SAFETY: `hwnd` is null or a live control window; the buffer is sized from
// the returned text length.
unsafe fn window_text(hwnd: HWND) -> String {
    // SAFETY: `hwnd` is the control whose text is read.
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; length as usize + 1];
    // SAFETY: `buffer` has room for the returned length plus a terminator,
    // and `hwnd` is live.
    let copied = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

/// Render the dialog headlessly and report the enumerator call count.
#[cfg(test)]
pub(super) fn render_probe(plan: &DialogPlan) -> usize {
    let mut tester = super::ScriptedConnectionTester::new(Vec::<super::TestOutcome>::new());
    let mut enumerator = super::ScriptedEnumerator::new([super::EnumerateOutcome::Enumerated {
        names: vec!["Sales".to_owned()],
        truncated: false,
    }]);
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name: Vec<u16> = format!("FlexOdbcDialogProbe_{:?}\0", std::thread::current().id())
        .encode_utf16()
        .collect();
    // SAFETY: zeroed WNDCLASSW is valid, name is NUL-terminated and outlives
    // the call.
    let atom = unsafe {
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.style = 0x0001 | 0x0002;
        class.lpfnWndProc = Some(window_proc);
        class.hInstance = hinstance;
        class.hbrBackground = (COLOR_BTNFACE as usize + 1) as *mut c_void;
        class.lpszClassName = name.as_ptr();
        RegisterClassW(&class)
    };
    assert_ne!(atom, 0, "probe class registration failed");
    // SAFETY: name is NUL-terminated; no Rust reference is passed as the
    // creation parameter.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            name.as_ptr(),
            name.as_ptr(),
            WS_POPUP,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            700,
            150,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        )
    };
    assert!(!hwnd.is_null(), "probe window creation failed");
    let state = DialogState::new(plan, &mut tester, &mut enumerator);
    // SAFETY: hwnd is live and state outlives the window.
    unsafe {
        SetWindowLongPtrW(
            hwnd,
            GWLP_USERDATA,
            &state as *const DialogState<'_> as isize,
        );
        init_ui(hwnd, &state);
    }
    // SAFETY: hwnd is live; clear user data before destroying.
    unsafe {
        clear_user_data_and_destroy(hwnd);
        release_font(&state);
        UnregisterClassW(name.as_ptr(), hinstance);
    }
    drop(state);
    enumerator.observed().len()
}

#[cfg(test)]
mod tests;
