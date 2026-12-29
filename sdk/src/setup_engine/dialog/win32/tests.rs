use std::sync::{Arc, Mutex};

use windows_sys::Win32::Graphics::Gdi::{GetBkMode, GetObjectW, GetTextColor, LOGBRUSH, OPAQUE};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::NMHDR;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassLongPtrW, GetClassNameW, PeekMessageW};

use super::super::tests::{plan, values};
use super::super::{
    DialogOutcome, EnumerateOutcome, INTERNAL_ERROR_STATUS, PADDING, ScriptedConnectionTester,
    ScriptedEnumerator, TestOutcome,
};
use super::*;
use crate::setup_engine::engine::Mode;
use crate::setup_engine::schema;
use crate::sync::MutexExt;

const TCM_SETCURSEL: u32 = TCM_FIRST + 12;
const GCLP_HBRBACKGROUND: i32 = -10;

thread_local! {
    static RECORDED_DESTROY_USER_DATA: Cell<isize> = const { Cell::new(0) };
}

struct SeamReset;

impl SeamReset {
    fn new() -> Self {
        reset_seams();
        Self
    }
}

impl Drop for SeamReset {
    fn drop(&mut self) {
        reset_seams();
        drain_messages();
    }
}

fn reset_seams() {
    set_test_panic(TestPanic::None);
    set_test_script(TestScript::None);
    set_headless(false);
    SHOW_MESSAGE_HOOK.with(|slot| *slot.borrow_mut() = None);
    set_class_name_override(None);
    set_unregister_failures(0);
    LAST_UNREGISTER_PROBE.with(|probe| probe.set(UnregisterProbe::default()));
    UNREGISTER_FAILED.store(false, Ordering::Release);
    set_module_handle_failure(false);
    RECORDED_DESTROY_USER_DATA.with(|cell| cell.set(0));
}

fn drain_messages() {
    // SAFETY: MSG is plain-old data and PeekMessageW removes this
    // thread's messages.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {}
    }
}

unsafe extern "system" fn recording_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_DESTROY {
        // SAFETY: hwnd is the window being destroyed.
        let user_data = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
        RECORDED_DESTROY_USER_DATA.with(|cell| cell.set(user_data));
    }
    // SAFETY: forwards the message to the dialog window procedure.
    unsafe { window_proc(hwnd, message, wparam, lparam) }
}

fn register_test_class(
    name: &[u16],
    hinstance: HINSTANCE,
    proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
) -> ClassRegistration {
    // SAFETY: zeroed WNDCLASSW is valid, name is NUL-terminated and
    // outlives the call.
    let atom = unsafe {
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.style = 0x0001 | 0x0002;
        class.lpfnWndProc = Some(proc);
        class.hInstance = hinstance;
        class.hbrBackground = (COLOR_BTNFACE as usize + 1) as *mut c_void;
        class.lpszClassName = name.as_ptr();
        RegisterClassW(&class)
    };
    assert_ne!(atom, 0, "test class registration failed");
    ClassRegistration {
        name: name.to_vec(),
        hinstance,
        owned: true,
    }
}

fn test_class_name(tag: &str) -> Vec<u16> {
    format!("FlexOdbcDialogTest_{tag}\0")
        .encode_utf16()
        .collect()
}

fn create_hidden_window(name: &[u16], hinstance: HINSTANCE) -> HWND {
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
            200,
            150,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        )
    };
    assert!(!hwnd.is_null(), "CreateWindowExW failed");
    hwnd
}

fn scripted() -> (ScriptedConnectionTester, ScriptedEnumerator) {
    (
        ScriptedConnectionTester::new(Vec::<TestOutcome>::new()),
        ScriptedEnumerator::new(Vec::<EnumerateOutcome>::new()),
    )
}

fn state_pointer(state: &DialogState<'_>) -> isize {
    state as *const DialogState<'_> as isize
}

fn create_hidden_window_sized(name: &[u16], hinstance: HINSTANCE, width: i32, height: i32) -> HWND {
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
            width,
            height,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        )
    };
    assert!(!hwnd.is_null(), "CreateWindowExW failed");
    hwnd
}

fn with_dialog<R>(
    dialog_plan: &DialogPlan,
    tester: &mut dyn ConnectionTester,
    enumerator: &mut dyn Enumerator,
    tag: &str,
    width: i32,
    f: impl FnOnce(HWND, &DialogState<'_>) -> R,
) -> R {
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name = test_class_name(tag);
    let class = register_test_class(&name, hinstance, recording_window_proc);
    let hwnd = create_hidden_window_sized(&name, hinstance, width, 150);
    let state = DialogState::new(dialog_plan, tester, enumerator);
    // SAFETY: hwnd is live and state outlives the window.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_pointer(&state));
        init_ui(hwnd, &state);
    }
    let result = f(hwnd, &state);
    // SAFETY: hwnd is live; clear user data before destroying.
    unsafe {
        clear_user_data_and_destroy(hwnd);
        release_font(&state);
        class.unregister();
    }
    result
}

fn window_rect(hwnd: HWND) -> RECT {
    // SAFETY: `RECT` is plain-old data and zero is a valid bit pattern.
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: hwnd is live and rect is a valid out-parameter.
    unsafe {
        GetWindowRect(hwnd, &mut rect);
    }
    rect
}

fn relative_rect(parent: HWND, child: HWND) -> RECT {
    let parent_rect = window_rect(parent);
    let child_rect = window_rect(child);
    RECT {
        left: child_rect.left - parent_rect.left,
        top: child_rect.top - parent_rect.top,
        right: child_rect.right - parent_rect.left,
        bottom: child_rect.bottom - parent_rect.top,
    }
}

fn client_size(hwnd: HWND) -> (i32, i32) {
    // SAFETY: `RECT` is plain-old data and zero is a valid bit pattern.
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: hwnd is live and rect is a valid out-parameter.
    unsafe {
        GetClientRect(hwnd, &mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn style_of(hwnd: HWND) -> u32 {
    // SAFETY: hwnd is live.
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 }
}

fn ex_style_of(hwnd: HWND) -> u32 {
    // SAFETY: hwnd is live.
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

fn is_visible(hwnd: HWND) -> bool {
    style_of(hwnd) & WS_VISIBLE != 0
}

fn class_name_of(hwnd: HWND) -> String {
    let mut buffer = [0u16; 64];
    // SAFETY: hwnd is live and buffer is a valid out-parameter.
    let length = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

fn normalized_text(hwnd: HWND) -> String {
    // SAFETY: hwnd is a live control window.
    unsafe { window_text(hwnd) }.replace("\r\n", "\n")
}

fn click(hwnd: HWND, id: i32) {
    // SAFETY: hwnd is live and WM_COMMAND is synchronous.
    unsafe {
        SendMessageW(
            hwnd,
            WM_COMMAND,
            ((BN_CLICKED as usize) << 16) | id as usize,
            0,
        );
    }
}

#[test]
fn window_proc_contains_a_panic_and_clears_user_data() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name = test_class_name("window_proc_panic");
    let class = register_test_class(&name, hinstance, recording_window_proc);
    let hwnd = create_hidden_window(&name, hinstance);
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
    // SAFETY: hwnd is live.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_pointer(&state));
    }
    set_test_panic(TestPanic::WindowProc);
    // SAFETY: hwnd is live and the message is synchronous.
    let result = unsafe { SendMessageW(hwnd, WM_CLOSE, 0, 0) };
    assert_eq!(result, 0);
    assert_eq!(RECORDED_DESTROY_USER_DATA.with(Cell::get), 0);
    // SAFETY: IsWindow validates the handle.
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
    assert!(state.panicked.get());
    assert!(state.done.get());
    // SAFETY: the window is destroyed and the class is owned.
    unsafe {
        class.unregister();
    }
}

#[test]
fn window_proc_normal_dispatch_keeps_user_data() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name = test_class_name("window_proc_normal");
    let class = register_test_class(&name, hinstance, recording_window_proc);
    let hwnd = create_hidden_window(&name, hinstance);
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
    let pointer = state_pointer(&state);
    // SAFETY: hwnd is live.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, pointer);
    }
    // SAFETY: hwnd is live and WM_APP is a user-defined message.
    let expected = unsafe { DefWindowProcW(hwnd, WM_APP, 0, 0) };
    // SAFETY: hwnd is live and WM_APP is a user-defined message.
    let result = unsafe { SendMessageW(hwnd, WM_APP, 0, 0) };
    assert_eq!(result, expected);
    // SAFETY: hwnd is live.
    assert_eq!(unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) }, pointer);
    // SAFETY: IsWindow validates the handle.
    assert_ne!(unsafe { IsWindow(hwnd) }, 0);
    // SAFETY: clear user data before destroying the live window.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        DestroyWindow(hwnd);
        class.unregister();
    }
}

#[test]
fn dialog_guard_clears_user_data_and_destroys_on_unwind() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name = test_class_name("guard_unwind");
    let class = register_test_class(&name, hinstance, recording_window_proc);
    let hwnd = create_hidden_window(&name, hinstance);
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
    // SAFETY: hwnd is live.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_pointer(&state));
    }
    let guard = DialogWindowGuard::new(hwnd, class);
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _guard = guard;
        panic!("guard unwind");
    }));
    assert!(result.is_err());
    assert_eq!(RECORDED_DESTROY_USER_DATA.with(Cell::get), 0);
    // SAFETY: IsWindow validates the handle.
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
    assert!(!class_exists(hinstance, &name));
}

#[test]
fn dialog_guard_clears_user_data_on_normal_path() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name = test_class_name("guard_normal");
    let class = register_test_class(&name, hinstance, recording_window_proc);
    let hwnd = create_hidden_window(&name, hinstance);
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
    // SAFETY: hwnd is live.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_pointer(&state));
    }
    let guard = DialogWindowGuard::new(hwnd, class);
    drop(guard);
    assert_eq!(RECORDED_DESTROY_USER_DATA.with(Cell::get), 0);
    // SAFETY: IsWindow validates the handle.
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
    assert!(!class_exists(hinstance, &name));
}

#[test]
fn dialog_guard_releases_the_font_on_unwind() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name = test_class_name("guard_font");
    let class = register_test_class(&name, hinstance, recording_window_proc);
    let hwnd = create_hidden_window(&name, hinstance);
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
    let (font, is_stock) = ui_font();
    state.font.set(font);
    state.font_is_stock.set(is_stock);
    // SAFETY: hwnd is live.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_pointer(&state));
    }
    let guard = DialogWindowGuard::with_state(hwnd, class, &state);
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _guard = guard;
        panic!("guard font unwind");
    }));
    assert!(result.is_err());
    assert!(state.font.get().is_null());
    // SAFETY: IsWindow validates the handle.
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
    assert!(!class_exists(hinstance, &name));
}

#[test]
fn dialog_position_centers_on_owner_and_clamps_to_work_area() {
    let work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    let owner = RECT {
        left: 100,
        top: 50,
        right: 900,
        bottom: 650,
    };
    assert_eq!(centered_position(Some(owner), work, 500, 400), (250, 150));
    let edge = RECT {
        left: -400,
        top: 1000,
        right: 100,
        bottom: 1100,
    };
    assert_eq!(centered_position(Some(edge), work, 500, 400), (0, 640));
    assert_eq!(centered_position(None, work, 500, 400), (710, 320));
}

#[test]
fn dialog_position_uses_live_owner_and_falls_back_without_one() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name = test_class_name("position");
    let class = register_test_class(&name, hinstance, recording_window_proc);
    let owner = create_hidden_window_sized(&name, hinstance, 400, 300);
    // SAFETY: owner is live and the placement is explicit.
    unsafe {
        MoveWindow(owner, 200, 120, 400, 300, 0);
    }
    let owner_rect = window_rect(owner);
    let owner_work = monitor_work_area(owner);
    assert_eq!(
        dialog_position(owner as isize, 500, 354),
        centered_position(Some(owner_rect), owner_work, 500, 354)
    );
    let no_owner_work = monitor_work_area(ptr::null_mut());
    assert_eq!(
        dialog_position(0, 500, 354),
        centered_position(None, no_owner_work, 500, 354)
    );
    assert_eq!(
        dialog_position(0x1234, 500, 354),
        centered_position(None, no_owner_work, 500, 354)
    );
    // SAFETY: owner is live and has no attached dialog state; the class
    // is no longer referenced by any window.
    unsafe {
        clear_user_data_and_destroy(owner);
        class.unregister();
    }
}

#[test]
fn run_returns_cancel_and_clears_user_data_after_wm_close() {
    let _reset = SeamReset::new();
    set_headless(true);
    set_test_script(TestScript::Close);
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
    assert_eq!(outcome, DialogOutcome::Cancel);
    let probe = last_run_probe();
    assert_eq!(probe.user_data_before_destroy, 0);
    assert!(!probe.window_alive_after_destroy);
    let hinstance = dialog_module_handle().expect("dialog module handle");
    assert!(!class_exists(hinstance, &probe.class_name));
}

#[test]
fn init_ui_panic_sets_inline_internal_error_status_and_cancels() {
    let _reset = SeamReset::new();
    set_headless(true);
    set_test_panic(TestPanic::InitUi);
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
    assert_eq!(outcome, DialogOutcome::Cancel);
    let probe = last_run_probe();
    assert_eq!(probe.status_text, INTERNAL_ERROR_STATUS);
    assert_eq!(probe.user_data_before_destroy, 0);
    assert!(!probe.window_alive_after_destroy);
    let hinstance = dialog_module_handle().expect("dialog module handle");
    assert!(!class_exists(hinstance, &probe.class_name));
}

#[test]
fn message_loop_panic_sets_inline_internal_error_status_and_cancels() {
    let _reset = SeamReset::new();
    set_headless(true);
    set_test_script(TestScript::Close);
    set_test_panic(TestPanic::LoopBody);
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
    assert_eq!(outcome, DialogOutcome::Cancel);
    let probe = last_run_probe();
    assert_eq!(probe.status_text, INTERNAL_ERROR_STATUS);
    assert_eq!(probe.user_data_before_destroy, 0);
    assert!(!probe.window_alive_after_destroy);
    let hinstance = dialog_module_handle().expect("dialog module handle");
    assert!(!class_exists(hinstance, &probe.class_name));
}

#[test]
fn message_loop_reposts_wm_quit_with_its_wparam() {
    let _reset = SeamReset::new();
    set_headless(true);
    set_test_script(TestScript::QuitWith(7));
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
    assert_eq!(outcome, DialogOutcome::Cancel);
    // SAFETY: MSG is plain-old data; PeekMessageW reads this thread's queue.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: message is a valid out-parameter.
    let peeked = unsafe { PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) };
    assert_ne!(peeked, 0);
    assert_eq!(message.message, WM_QUIT);
    assert_eq!(message.wParam, 7);
    let probe = last_run_probe();
    assert!(!probe.window_alive_after_destroy);
    let hinstance = dialog_module_handle().expect("dialog module handle");
    assert!(!class_exists(hinstance, &probe.class_name));
}

#[test]
fn get_message_error_is_a_cancel_not_a_normal_exit() {
    let _reset = SeamReset::new();
    set_headless(true);
    set_test_panic(TestPanic::GetMessageError);
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
    assert_eq!(outcome, DialogOutcome::Cancel);
    let probe = last_run_probe();
    assert_eq!(probe.status_text, INTERNAL_ERROR_STATUS);
    assert_eq!(probe.user_data_before_destroy, 0);
    assert!(!probe.window_alive_after_destroy);
    // SAFETY: MSG is plain-old data; PeekMessageW reads this thread's queue.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: message is a valid out-parameter.
    let peeked = unsafe { PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) };
    assert_eq!(peeked, 0);
    let hinstance = dialog_module_handle().expect("dialog module handle");
    assert!(!class_exists(hinstance, &probe.class_name));
}

#[test]
fn finish_destroys_the_window_without_holding_a_state_borrow() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name = test_class_name("finish");
    let class = register_test_class(&name, hinstance, recording_window_proc);
    let hwnd = create_hidden_window(&name, hinstance);
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
    // SAFETY: hwnd is live.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_pointer(&state));
        finish(hwnd, &state, DialogOutcome::Cancel);
    }
    assert!(state.done.get());
    // SAFETY: IsWindow validates the handle.
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
    assert!(matches!(
        state.outcome.borrow().as_ref(),
        Some(DialogOutcome::Cancel)
    ));
    // SAFETY: the window is destroyed and the class is owned.
    unsafe {
        class.unregister();
    }
}

#[test]
fn submit_error_shows_message_box_without_holding_a_state_borrow() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name = test_class_name("submit");
    let class = register_test_class(&name, hinstance, recording_window_proc);
    let hwnd = create_hidden_window(&name, hinstance);
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let state = DialogState::new(&dialog_plan, &mut tester, &mut enumerator);
    let pointer = state_pointer(&state);
    // SAFETY: hwnd is live.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, pointer);
    }
    let shown = Arc::new(Mutex::new(Vec::new()));
    let shown_clone = Arc::clone(&shown);
    set_show_message_hook(move |text| {
        // SAFETY: state and hwnd outlive the synchronous submit call.
        let state = unsafe { &*(pointer as *const DialogState<'_>) };
        let _problems = state.model.borrow().problems().len();
        // SAFETY: hwnd is live; WM_SIZE re-enters window_proc.
        unsafe {
            SendMessageW(hwnd, WM_SIZE, 0, 0);
        }
        shown_clone.lock_recover().push(text.to_owned());
    });
    // SAFETY: hwnd is live and the hook returns without blocking.
    unsafe {
        submit(hwnd, &state);
    }
    let messages = shown.lock_recover().clone();
    assert_eq!(messages.len(), 1);
    assert!(
        messages[0].contains("Server is required"),
        "unexpected message: {:?}",
        messages[0]
    );
    // SAFETY: hwnd is live; clear user data before destroying.
    unsafe {
        clear_user_data_and_destroy(hwnd);
        class.unregister();
    }
}

#[test]
fn dialog_state_drops_exactly_once_after_the_loop() {
    let _reset = SeamReset::new();
    set_headless(true);
    set_test_script(TestScript::Close);
    let before = DIALOG_STATE_DROPS.with(Cell::get);
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    for _ in 0..2 {
        let (mut tester, mut enumerator) = scripted();
        let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
        assert_eq!(outcome, DialogOutcome::Cancel);
    }
    let after = DIALOG_STATE_DROPS.with(Cell::get);
    assert_eq!(after - before, 2);
}

#[test]
fn dialog_class_registers_and_unregisters_twice() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name = dialog_class_name(hinstance);
    for _ in 0..2 {
        let registration = register_dialog_class(&name, hinstance).expect("register");
        assert!(registration.owned);
        assert!(class_exists(hinstance, &name));
        // SAFETY: the registration owns the class.
        unsafe {
            registration.unregister();
        }
        assert!(!class_exists(hinstance, &name));
    }
}

#[test]
fn dialog_class_reuses_an_already_registered_class() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name = dialog_class_name(hinstance);
    let first = register_dialog_class(&name, hinstance).expect("first register");
    assert!(first.owned);
    let second = register_dialog_class(&name, hinstance).expect("second register");
    assert!(!second.owned);
    // SAFETY: a not-owned registration leaves the class registered.
    unsafe {
        second.unregister();
    }
    assert!(class_exists(hinstance, &name));
    // SAFETY: the first registration owns the class.
    unsafe {
        first.unregister();
    }
    assert!(!class_exists(hinstance, &name));
}

#[test]
fn dialog_class_registration_reports_a_non_exists_failure() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    assert!(register_dialog_class(&[], hinstance).is_err());
    set_headless(true);
    set_test_script(TestScript::Close);
    set_class_name_override(Some(Vec::new()));
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
    assert_eq!(outcome, DialogOutcome::Cancel);
    assert_eq!(last_run_probe().window, 0);
}

#[test]
fn dialog_class_registration_reports_a_register_class_error() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let long_name: Vec<u16> = format!("FlexOdbcDialogTest_{}\0", "A".repeat(300))
        .encode_utf16()
        .collect();
    match register_dialog_class(&long_name, hinstance) {
        Err(()) => {}
        Ok(registration) => {
            // SAFETY: the registration reports it owns the class.
            unsafe {
                registration.unregister();
            }
            panic!("RegisterClassW unexpectedly accepted an over-long class name");
        }
    }
}

#[test]
fn dialog_class_names_are_per_module_handle() {
    let _reset = SeamReset::new();
    let first_handle = dialog_module_handle().expect("dialog module handle");
    let kernel32: Vec<u16> = "kernel32.dll\0".encode_utf16().collect();
    // SAFETY: the module name is NUL-terminated.
    let second_handle = unsafe { GetModuleHandleW(kernel32.as_ptr()) };
    assert!(!second_handle.is_null());
    assert_ne!(first_handle, second_handle);
    let first_name = dialog_class_name(first_handle);
    let second_name = dialog_class_name(second_handle);
    assert_ne!(first_name, second_name);
    let first = register_dialog_class(&first_name, first_handle).expect("first class");
    let second = register_dialog_class(&second_name, second_handle).expect("second class");
    assert!(first.owned && second.owned);
    assert!(class_exists(first_handle, &first_name));
    assert!(class_exists(second_handle, &second_name));
    // SAFETY: both registrations own their classes.
    unsafe {
        first.unregister();
        second.unregister();
    }
    assert!(!class_exists(first_handle, &first_name));
    assert!(!class_exists(second_handle, &second_name));
}

#[test]
fn dialog_class_uses_the_module_handle_of_window_proc() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let mut direct: HINSTANCE = ptr::null_mut();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: window_proc is an address in this module.
    unsafe {
        GetModuleHandleExW(flags, window_proc as *const () as *const u16, &mut direct);
    }
    assert_eq!(hinstance, direct);
    let name = dialog_class_name(hinstance);
    let registration = register_dialog_class(&name, hinstance).expect("register");
    assert!(class_exists(hinstance, &name));
    // SAFETY: the registration owns the class.
    unsafe {
        registration.unregister();
    }
}

#[test]
fn dialog_class_unregister_retries_and_records_its_outcome() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name = dialog_class_name(hinstance);

    let registration = register_dialog_class(&name, hinstance).expect("register");
    set_unregister_failures(2);
    // SAFETY: the registration owns the class.
    unsafe {
        registration.unregister();
    }
    let probe = last_unregister_probe();
    assert_eq!(probe.calls, 3);
    assert!(probe.succeeded);
    assert!(!unregister_failed());
    assert!(!class_exists(hinstance, &name));

    let registration = register_dialog_class(&name, hinstance).expect("register again");
    set_unregister_failures(UNREGISTER_ATTEMPTS);
    // SAFETY: the registration owns the class.
    unsafe {
        registration.unregister();
    }
    let probe = last_unregister_probe();
    assert_eq!(probe.calls, UNREGISTER_ATTEMPTS);
    assert!(!probe.succeeded);
    assert!(unregister_failed());
    assert!(class_exists(hinstance, &name));
    set_unregister_failures(0);
    // SAFETY: the name buffer outlives the call.
    let removed = unsafe { UnregisterClassW(name.as_ptr(), hinstance) };
    assert_ne!(removed, 0);
    assert!(!class_exists(hinstance, &name));
}

#[test]
fn run_cancels_when_the_module_handle_is_unavailable() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let name: Vec<u16> = "FlexOdbcModuleFailureTest\0".encode_utf16().collect();
    assert!(!class_exists(hinstance, &name));
    set_class_name_override(Some(name.clone()));
    set_headless(true);
    set_test_script(TestScript::Close);
    set_module_handle_failure(true);
    assert!(dialog_module_handle().is_none());
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
    assert_eq!(outcome, DialogOutcome::Cancel);
    assert_eq!(last_run_probe().window, 0);
    assert!(!class_exists(hinstance, &name));
    set_module_handle_failure(false);
    assert!(dialog_module_handle().is_some());
}

#[test]
fn child_returns_null_when_the_module_handle_is_unavailable() {
    let _reset = SeamReset::new();
    set_module_handle_failure(true);
    // SAFETY: the seam fails before the parent window is touched.
    let hwnd = unsafe { child(ptr::null_mut(), "STATIC", "", 0, 1) };
    assert!(hwnd.is_null());
}

#[test]
fn run_registers_and_unregisters_the_class_around_the_loop() {
    let _reset = SeamReset::new();
    set_headless(true);
    set_test_script(TestScript::Close);
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let mut names: Vec<Vec<u16>> = Vec::new();
    for _ in 0..2 {
        let (mut tester, mut enumerator) = scripted();
        let outcome = run(0, &dialog_plan, &mut tester, &mut enumerator);
        assert_eq!(outcome, DialogOutcome::Cancel);
        let probe = last_run_probe();
        assert_eq!(probe.window_hinstance, hinstance as isize);
        assert!(probe.class_existed_during_loop);
        assert!(!probe.class_name.is_empty());
        assert!(!class_exists(hinstance, &probe.class_name));
        names.push(probe.class_name);
    }
    assert_ne!(names[0], names[1]);
}

#[test]
fn overlapping_dialog_runs_use_distinct_classes_and_unregister_independently() {
    let _reset = SeamReset::new();
    let hinstance = dialog_module_handle().expect("dialog module handle");
    let first_name = run_class_name(hinstance);
    let second_name = run_class_name(hinstance);
    assert_ne!(first_name, second_name);
    let first_class = register_dialog_class(&first_name, hinstance).expect("first class");
    let second_class = register_dialog_class(&second_name, hinstance).expect("second class");
    assert!(first_class.owned && second_class.owned);
    assert!(class_exists(hinstance, &first_name));
    assert!(class_exists(hinstance, &second_name));
    let first_hwnd = create_hidden_window(&first_name, hinstance);
    let second_hwnd = create_hidden_window(&second_name, hinstance);
    // SAFETY: first_hwnd is a live window.
    unsafe {
        DestroyWindow(first_hwnd);
    }
    // SAFETY: the first window is destroyed and first_class owns its class.
    unsafe {
        first_class.unregister();
    }
    assert!(!class_exists(hinstance, &first_name));
    assert!(class_exists(hinstance, &second_name));
    // SAFETY: second_hwnd is a live window.
    unsafe {
        DestroyWindow(second_hwnd);
    }
    // SAFETY: the second window is destroyed and second_class owns its class.
    unsafe {
        second_class.unregister();
    }
    assert!(!class_exists(hinstance, &first_name));
    assert!(!class_exists(hinstance, &second_name));
}

#[test]
fn static_labels_paint_on_the_dialog_background() {
    let _reset = SeamReset::new();
    let mut dialog_plan = plan(Mode::Add, Some("Sales"));
    dialog_plan.required_only = true;
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &dialog_plan,
        &mut tester,
        &mut enumerator,
        "static_bg",
        700,
        |hwnd, state| {
            // SAFETY: hwnd is live.
            let class_brush = unsafe { GetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND) };
            assert_eq!(class_brush, COLOR_BTNFACE as usize + 1);
            // SAFETY: GetSysColorBrush has no preconditions.
            let background = unsafe { GetSysColorBrush(COLOR_BTNFACE) };
            assert!(!background.is_null());
            // SAFETY: GetSysColorBrush has no preconditions.
            let window_brush = unsafe { GetSysColorBrush(COLOR_WINDOW) };
            assert!(!window_brush.is_null());
            // SAFETY: a null reference DC creates a memory DC.
            let hdc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
            assert!(!hdc.is_null());

            let name_label = state.name_label.get();
            assert!(!name_label.is_null());
            // SAFETY: hwnd, hdc, and name_label are live.
            let result = unsafe {
                SendMessageW(hwnd, WM_CTLCOLORSTATIC, hdc as WPARAM, name_label as LPARAM)
            };
            assert_eq!(result, background as LRESULT);
            // SAFETY: hdc is live.
            assert_eq!(unsafe { GetBkMode(hdc) }, TRANSPARENT as i32);
            // SAFETY: hdc is live.
            assert_eq!(unsafe { GetTextColor(hdc) }, unsafe {
                GetSysColor(COLOR_WINDOWTEXT)
            });

            let controls = state.controls.borrow().clone();
            let disabled = controls
                .iter()
                .find(|control| control.disabled && !control.label.is_null())
                .expect("disabled field label");
            // SAFETY: hwnd, hdc, and the label are live.
            let result = unsafe {
                SendMessageW(
                    hwnd,
                    WM_CTLCOLORSTATIC,
                    hdc as WPARAM,
                    disabled.label as LPARAM,
                )
            };
            assert_eq!(result, background as LRESULT);
            // SAFETY: hdc is live.
            assert_eq!(unsafe { GetBkMode(hdc) }, TRANSPARENT as i32);
            // SAFETY: hdc is live.
            assert_eq!(unsafe { GetTextColor(hdc) }, unsafe {
                GetSysColor(COLOR_GRAYTEXT)
            });

            let checkbox = controls
                .iter()
                .find(|control| control.kind == ControlKind::Checkbox)
                .expect("checkbox");
            // SAFETY: hwnd, hdc, and the checkbox are live.
            let result = unsafe {
                SendMessageW(
                    hwnd,
                    WM_CTLCOLORBTN,
                    hdc as WPARAM,
                    checkbox.input as LPARAM,
                )
            };
            assert_eq!(result, background as LRESULT);
            // SAFETY: hdc is live.
            assert_eq!(unsafe { GetBkMode(hdc) }, TRANSPARENT as i32);
            // SAFETY: hdc is live.
            assert_eq!(unsafe { GetTextColor(hdc) }, unsafe {
                GetSysColor(COLOR_GRAYTEXT)
            });

            let status = state.status.get();
            assert!(!status.is_null());
            // SAFETY: hwnd, hdc, and status are live.
            let result =
                unsafe { SendMessageW(hwnd, WM_CTLCOLORSTATIC, hdc as WPARAM, status as LPARAM) };
            assert_eq!(result, window_brush as LRESULT);
            // SAFETY: hdc is live.
            assert_eq!(unsafe { GetBkMode(hdc) }, TRANSPARENT as i32);
            // SAFETY: hdc is live.
            assert_eq!(unsafe { GetTextColor(hdc) }, unsafe {
                GetSysColor(COLOR_WINDOWTEXT)
            });

            // SAFETY: `LOGBRUSH` is plain-old data and zero is valid.
            let mut logbrush: LOGBRUSH = unsafe { std::mem::zeroed() };
            // SAFETY: background is a live brush and logbrush is a valid
            // out-parameter.
            let got = unsafe {
                GetObjectW(
                    background as HGDIOBJ,
                    std::mem::size_of::<LOGBRUSH>() as i32,
                    &mut logbrush as *mut LOGBRUSH as *mut c_void,
                )
            };
            assert_ne!(got, 0);
            // SAFETY: GetSysColor has no preconditions.
            assert_eq!(logbrush.lbColor, unsafe { GetSysColor(COLOR_BTNFACE) });

            // SAFETY: `LOGBRUSH` is plain-old data and zero is valid.
            let mut window_logbrush: LOGBRUSH = unsafe { std::mem::zeroed() };
            // SAFETY: window_brush is a live brush and window_logbrush is
            // a valid out-parameter.
            let got = unsafe {
                GetObjectW(
                    window_brush as HGDIOBJ,
                    std::mem::size_of::<LOGBRUSH>() as i32,
                    &mut window_logbrush as *mut LOGBRUSH as *mut c_void,
                )
            };
            assert_ne!(got, 0);
            // SAFETY: GetSysColor has no preconditions.
            assert_eq!(window_logbrush.lbColor, unsafe {
                GetSysColor(COLOR_WINDOW)
            });

            // SAFETY: hdc is the memory DC created above.
            unsafe {
                DeleteDC(hdc);
            }
        },
    );
}

#[test]
fn push_button_keeps_default_painting_on_wm_ctlcolorbtn() {
    let _reset = SeamReset::new();
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &dialog_plan,
        &mut tester,
        &mut enumerator,
        "push_button_btn_color",
        700,
        |hwnd, state| {
            // SAFETY: a null reference DC creates a memory DC.
            let hdc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
            assert!(!hdc.is_null());
            let terminal = state.terminal.get();
            assert!(!terminal.is_null());
            let style = style_of(terminal);
            let kind = style & BS_TYPEMASK;
            assert!(kind == BS_PUSHBUTTON || kind == BS_DEFPUSHBUTTON);
            // SAFETY: hdc is live.
            unsafe {
                SetBkMode(hdc, OPAQUE as i32);
            }
            // SAFETY: hwnd, hdc, and terminal are live.
            let result =
                unsafe { SendMessageW(hwnd, WM_CTLCOLORBTN, hdc as WPARAM, terminal as LPARAM) };
            // SAFETY: hdc is live.
            assert_eq!(
                unsafe { GetBkMode(hdc) },
                OPAQUE as i32,
                "a push button keeps default painting, not the transparent checkbox path"
            );
            // SAFETY: hwnd, hdc, and terminal are live.
            let default =
                unsafe { DefWindowProcW(hwnd, WM_CTLCOLORBTN, hdc as WPARAM, terminal as LPARAM) };
            assert_eq!(result, default, "a push button keeps default painting");
            // SAFETY: hdc is the memory DC created above.
            unsafe {
                DeleteDC(hdc);
            }
        },
    );
}

#[test]
fn tab_page_background_matches_the_dialog_background() {
    let _reset = SeamReset::new();
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &dialog_plan,
        &mut tester,
        &mut enumerator,
        "tab_page_bg",
        700,
        |hwnd, state| {
            let tab = state.tab.get();
            assert!(is_visible(tab), "multi-group schema shows the tab control");
            assert_eq!(class_name_of(tab), "SysTabControl32");
            // The SysTabControl32 page area paints with COLOR_BTNFACE, so
            // the dialog class brush must be the same system color.
            // SAFETY: hwnd is live.
            let class_brush = unsafe { GetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND) };
            assert_eq!(class_brush, COLOR_BTNFACE as usize + 1);
            // SAFETY: GetSysColorBrush has no preconditions.
            let background = unsafe { GetSysColorBrush(COLOR_BTNFACE) };
            assert!(!background.is_null());
            // SAFETY: GetSysColorBrush has no preconditions.
            let window_brush = unsafe { GetSysColorBrush(COLOR_WINDOW) };
            assert!(!window_brush.is_null());
            // SAFETY: a null reference DC creates a memory DC.
            let hdc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
            assert!(!hdc.is_null());

            let tab_rect = relative_rect(hwnd, tab);
            let mut display = RECT {
                left: tab_rect.left,
                top: tab_rect.top,
                right: tab_rect.right,
                bottom: tab_rect.bottom,
            };
            // SAFETY: tab is live and display is a valid in/out rect.
            unsafe {
                SendMessageW(tab, TCM_ADJUSTRECT, 0, &mut display as *mut RECT as LPARAM);
            }

            let controls = state.controls.borrow().clone();
            let label = controls
                .iter()
                .find(|control| !control.label.is_null())
                .expect("field label on the tab page");
            let label_rect = relative_rect(hwnd, label.label);
            assert!(
                label_rect.left >= display.left
                    && label_rect.right <= display.right
                    && label_rect.top >= display.top
                    && label_rect.bottom <= display.bottom,
                "label lies on the tab page"
            );
            // SAFETY: hwnd, hdc, and the label are live.
            let result = unsafe {
                SendMessageW(
                    hwnd,
                    WM_CTLCOLORSTATIC,
                    hdc as WPARAM,
                    label.label as LPARAM,
                )
            };
            assert_eq!(result, background as LRESULT);
            // SAFETY: hdc is live.
            assert_eq!(unsafe { GetBkMode(hdc) }, TRANSPARENT as i32);

            let checkbox = controls
                .iter()
                .find(|control| control.kind == ControlKind::Checkbox)
                .expect("checkbox on the tab page");
            let checkbox_rect = relative_rect(hwnd, checkbox.input);
            assert!(
                checkbox_rect.left >= display.left
                    && checkbox_rect.right <= display.right
                    && checkbox_rect.top >= display.top
                    && checkbox_rect.bottom <= display.bottom,
                "checkbox lies on the tab page"
            );
            // SAFETY: hwnd, hdc, and the checkbox are live.
            let result = unsafe {
                SendMessageW(
                    hwnd,
                    WM_CTLCOLORBTN,
                    hdc as WPARAM,
                    checkbox.input as LPARAM,
                )
            };
            assert_eq!(result, background as LRESULT);
            // SAFETY: hdc is live.
            assert_eq!(unsafe { GetBkMode(hdc) }, TRANSPARENT as i32);

            let status = state.status.get();
            assert!(!status.is_null());
            // SAFETY: hwnd, hdc, and status are live.
            let result =
                unsafe { SendMessageW(hwnd, WM_CTLCOLORSTATIC, hdc as WPARAM, status as LPARAM) };
            assert_eq!(result, window_brush as LRESULT);

            // SAFETY: hdc is the memory DC created above.
            unsafe {
                DeleteDC(hdc);
            }
        },
    );
}

#[test]
fn label_column_width_is_content_aware() {
    let _reset = SeamReset::new();
    assert_eq!(label_column_width(&[]), MIN_LABEL_WIDTH);
    assert_eq!(label_column_width(&[0, 0]), MIN_LABEL_WIDTH);
    assert_eq!(label_column_width(&[-5, 10]), MIN_LABEL_WIDTH);
    assert_eq!(label_column_width(&[60, 120, 80]), 120);
    assert_eq!(label_column_width(&[10, 20]), MIN_LABEL_WIDTH);

    let shipped = schema::Schema::parse(include_str!("../../../../../config/setup-schema.json"))
        .expect("shipped schema");
    let mut shipped_plan = plan(Mode::Add, Some("Sales"));
    shipped_plan.schema = shipped;
    let model = DialogModel::new(&shipped_plan);
    let tabs = model.tabs();
    let mut labels = vec!["Data source name:".to_owned()];
    for field in &tabs[0].fields {
        if control_kind(field) != ControlKind::Checkbox {
            labels.push(field.label.clone());
        }
    }
    let (font, is_stock) = ui_font();
    // SAFETY: font is a live font or null.
    let measure = unsafe { TextMeasure::new(font) };
    let measured: Vec<i32> = labels.iter().map(|label| measure.width(label)).collect();
    let width = label_column_width(&measured);
    assert!(width >= MIN_LABEL_WIDTH);
    assert!(
        width < 170,
        "shipped label column {width} is narrower than the old 170 px"
    );
    drop(measure);
    if !is_stock && !font.is_null() {
        // SAFETY: the font was created by ui_font and is no longer
        // selected into a DC.
        unsafe {
            DeleteObject(font);
        }
    }
}

#[test]
fn label_column_is_shared_by_name_and_field_rows() {
    let _reset = SeamReset::new();
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &dialog_plan,
        &mut tester,
        &mut enumerator,
        "label_column",
        700,
        |hwnd, state| {
            let input_x = state.input_x.get();
            assert_eq!(input_x, MARGIN + state.label_column_width.get() + LABEL_GAP);
            let name_edit = state.name_edit.get();
            let name_label = state.name_label.get();
            let name_rect = relative_rect(hwnd, name_edit);
            assert_eq!(name_rect.left, input_x);
            let name_label_rect = relative_rect(hwnd, name_label);
            assert_eq!(name_label_rect.right, input_x - LABEL_GAP);
            assert_ne!(style_of(name_label) & SS_RIGHT, 0);

            let controls = state.controls.borrow().clone();
            for control in &controls {
                let input_rect = relative_rect(hwnd, control.input);
                assert_eq!(input_rect.left, input_x, "input column shared");
                if !control.label.is_null() {
                    let label_rect = relative_rect(hwnd, control.label);
                    assert_eq!(label_rect.right, input_x - LABEL_GAP);
                    assert_ne!(style_of(control.label) & SS_RIGHT, 0);
                }
            }
        },
    );

    let two_group = r#"{
      "version": 1,
      "groups": [
        {"name": "Long", "properties": [
          {"key": "A", "label": "A very long label name", "type": "string"}
        ]},
        {"name": "Short", "properties": [
          {"key": "B", "label": "X", "type": "string"}
        ]}
      ]
    }"#;
    let mut switch_plan = plan(Mode::ConnectPrompt, None);
    switch_plan.schema = schema::Schema::parse(two_group).expect("schema");
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &switch_plan,
        &mut tester,
        &mut enumerator,
        "label_column_switch",
        700,
        |hwnd, state| {
            let first_x = state.input_x.get();
            let first_width = state.label_column_width.get();
            assert!(first_width > MIN_LABEL_WIDTH);
            let tab = state.tab.get();
            // SAFETY: tab and hwnd are live; the header outlives the
            // synchronous message.
            unsafe {
                SendMessageW(tab, TCM_SETCURSEL, 1, 0);
                let mut header: NMHDR = std::mem::zeroed();
                header.code = TCN_SELCHANGE;
                SendMessageW(hwnd, WM_NOTIFY, 0, &header as *const NMHDR as LPARAM);
            }
            let second_x = state.input_x.get();
            let second_width = state.label_column_width.get();
            assert_eq!(second_width, MIN_LABEL_WIDTH);
            assert_ne!(first_x, second_x, "input column recomputed on tab switch");
            assert_eq!(second_x, MARGIN + second_width + LABEL_GAP);
            let controls = state.controls.borrow().clone();
            for control in &controls {
                let input_rect = relative_rect(hwnd, control.input);
                assert_eq!(input_rect.left, second_x);
            }
        },
    );
}

#[test]
fn layout_has_no_gap_between_fields_and_status_area() {
    let _reset = SeamReset::new();
    let shipped = schema::Schema::parse(include_str!("../../../../../config/setup-schema.json"))
        .expect("shipped schema");
    let mut shipped_plan = plan(Mode::Add, Some("Sales"));
    shipped_plan.schema = shipped;
    let (mut tester, mut enumerator) = scripted();
    let shipped_height = with_dialog(
        &shipped_plan,
        &mut tester,
        &mut enumerator,
        "layout_shipped",
        700,
        |hwnd, state| {
            assert_eq!(
                state.status_top.get(),
                state.field_top.get() + state.field_page.get() + SECTION_GAP
            );
            let (_, client_height) = client_size(hwnd);
            assert_eq!(
                client_height,
                state.button_y.get() + CONTROL_HEIGHT + MARGIN
            );
            assert_eq!(client_height, WINDOW_CLIENT_HEIGHT);
            assert!(
                !is_visible(state.scroll.get()),
                "scrollbar hidden when content fits"
            );
            client_height
        },
    );

    let one_field = r#"{
      "version": 1,
      "groups": [{"name": "Connection", "properties": [
        {"key": "Server", "label": "Server", "type": "string"}
      ]}]
    }"#;
    let mut short_plan = plan(Mode::Add, Some("Sales"));
    short_plan.schema = schema::Schema::parse(one_field).expect("schema");
    let (mut tester, mut enumerator) = scripted();
    let short_height = with_dialog(
        &short_plan,
        &mut tester,
        &mut enumerator,
        "layout_short",
        700,
        |hwnd, _state| client_size(hwnd).1,
    );
    assert_eq!(
        short_height, shipped_height,
        "fewer fields keep the fixed window height"
    );
}

#[test]
fn tall_schema_scrolls_in_fixed_height_layout() {
    let _reset = SeamReset::new();
    let mut properties = Vec::new();
    for index in 0..20 {
        properties.push(format!(
            r#"{{"key": "F{index}", "label": "Field {index}", "type": "string"}}"#
        ));
    }
    let tall = format!(
        r#"{{"version": 1, "groups": [{{"name": "Connection", "properties": [{}]}}]}}"#,
        properties.join(",")
    );
    let mut tall_plan = plan(Mode::Add, Some("Sales"));
    tall_plan.schema = schema::Schema::parse(&tall).expect("schema");
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &tall_plan,
        &mut tester,
        &mut enumerator,
        "tall_schema",
        700,
        |hwnd, state| {
            let (_, content) = state.model.borrow().layout();
            let expected_page = WINDOW_CLIENT_HEIGHT
                - MARGIN
                - CONTROL_HEIGHT
                - SECTION_GAP
                - state.status_height.get()
                - SECTION_GAP
                - state.field_top.get();
            assert_eq!(client_size(hwnd).1, WINDOW_CLIENT_HEIGHT);
            assert!(content > expected_page);
            assert_eq!(state.field_page.get(), expected_page);
            assert!(
                is_visible(state.scroll.get()),
                "scrollbar visible for tall content"
            );
            assert_eq!(
                state.status_top.get(),
                state.field_top.get() + state.field_page.get() + SECTION_GAP
            );
            assert!(state.button_y.get() >= state.status_top.get() + state.status_height.get());

            // SAFETY: hwnd is live and state owns its controls.
            unsafe {
                scroll_by(hwnd, state, 100_000);
            }
            let offset = state.model.borrow().scroll_offset();
            assert_eq!(offset, content - state.field_page.get());
            // SAFETY: hwnd is live and state owns its controls.
            unsafe {
                scroll_by(hwnd, state, -100_000);
            }
            assert_eq!(state.model.borrow().scroll_offset(), 0);
        },
    );
}

#[test]
fn combo_dropdown_shows_multiple_items() {
    let _reset = SeamReset::new();
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &dialog_plan,
        &mut tester,
        &mut enumerator,
        "combo_items",
        700,
        |hwnd, state| {
            let controls = state.controls.borrow().clone();
            let combo = controls
                .iter()
                .find(|control| control.kind == ControlKind::Dropdown)
                .expect("enum field combo");
            // SAFETY: the combo is a live child of hwnd.
            let item_height = unsafe { SendMessageW(combo.input, CB_GETITEMHEIGHT, 0, 0) } as i32;
            assert!(item_height > 0);
            // SAFETY: the combo is a live child of hwnd.
            let closed_height =
                unsafe { SendMessageW(combo.input, CB_GETITEMHEIGHT, usize::MAX, 0) } as i32;
            assert_eq!(closed_height, COMBO_SELECTION_HEIGHT);
            let input_rect = relative_rect(hwnd, combo.input);
            assert_eq!(
                input_rect.bottom - input_rect.top,
                CONTROL_HEIGHT,
                "closed combo matches the edit control height"
            );
            // A CBS_DROPDOWNLIST combo's window rect is its closed
            // height; the drop-down list height is reported separately
            // by CB_GETDROPPEDCONTROLRECT.
            let mut drop_rect: RECT = unsafe { std::mem::zeroed() };
            // SAFETY: the combo is a live child of hwnd and drop_rect is
            // a valid out-parameter for CB_GETDROPPEDCONTROLRECT.
            let ok = unsafe {
                SendMessageW(
                    combo.input,
                    CB_GETDROPPEDCONTROLRECT,
                    0,
                    &mut drop_rect as *mut RECT as LPARAM,
                )
            };
            assert_ne!(ok, 0, "CB_GETDROPPEDCONTROLRECT succeeds");
            let drop_height = drop_rect.bottom - drop_rect.top;
            assert!(
                drop_height >= 4 * item_height,
                "drop-down height {drop_height} shows multiple items (item {item_height})"
            );
            assert!(
                drop_height <= 8 * item_height + 4,
                "drop-down height {drop_height} stays within 8 items"
            );
            let style = style_of(combo.input);
            assert_ne!(style & WS_BORDER, 0);
            assert_eq!(style & CBS_DROPDOWNLIST, CBS_DROPDOWNLIST);
            assert_ne!(style & CBS_HASSTRINGS, 0);
            assert_ne!(style & WS_TABSTOP, 0);
        },
    );
}

#[test]
fn status_area_shows_the_complete_long_failure_text() {
    let _reset = SeamReset::new();
    let mut dialog_plan = plan(Mode::Add, Some("Sales"));
    dialog_plan.values = values(&[("Server", "db")]);
    let launch_failure = "the launched sidecar did not become ready after 3 attempts (exit code 2); stderr:\n--launch-material-stdin requires a value".to_owned();
    let long_failure = (0..30)
        .map(|index| format!("line {index}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut tester = ScriptedConnectionTester::new([
        TestOutcome::Failed {
            sql_state: None,
            message: launch_failure.clone(),
        },
        TestOutcome::Failed {
            sql_state: None,
            message: long_failure.clone(),
        },
    ]);
    let mut enumerator = ScriptedEnumerator::new(Vec::<EnumerateOutcome>::new());
    let message_shown = Arc::new(Mutex::new(false));
    let message_shown_clone = Arc::clone(&message_shown);
    set_show_message_hook(move |_| {
        *message_shown_clone.lock_recover() = true;
    });
    with_dialog(
        &dialog_plan,
        &mut tester,
        &mut enumerator,
        "status_long_failure",
        700,
        |hwnd, state| {
            let status = state.status.get();
            let test_button = state.test.get();

            click(hwnd, TEST_ID);
            let expected = format!("Connection failed: {launch_failure}");
            assert_eq!(normalized_text(status), expected);
            assert!(normalized_text(status).contains('\n'));
            assert!(normalized_text(status).contains("--launch-material-stdin requires a value"));
            let style = style_of(status);
            assert_ne!(style & ES_MULTILINE, 0);
            assert_ne!(style & ES_READONLY, 0);
            let (_, client_height) = client_size(hwnd);
            let status_height = state.status_height.get();
            let line_height = state.line_height.get();
            assert!(status_height >= line_height);
            assert!(status_height <= MAX_STATUS_LINES * line_height);
            assert!(
                status_height > line_height,
                "multi-line text grows the status row"
            );
            assert_eq!(
                client_height,
                state.button_y.get() + CONTROL_HEIGHT + MARGIN
            );
            assert!(!state.done.get());
            // SAFETY: hwnd is live.
            assert_ne!(unsafe { IsWindow(hwnd) }, 0);
            // SAFETY: the test button is a live child of hwnd.
            assert_ne!(unsafe { IsWindowEnabled(test_button) }, 0);
            assert!(!*message_shown.lock_recover(), "no message box for Test");

            click(hwnd, TEST_ID);
            let expected_long = format!("Connection failed: {long_failure}");
            assert_eq!(normalized_text(status), expected_long);
            assert_eq!(state.status_height.get(), MAX_STATUS_LINES * line_height);
            assert_ne!(
                style_of(status) & WS_VSCROLL,
                0,
                "long status is scrollable"
            );
            assert!(!*message_shown.lock_recover());
        },
    );
}

#[test]
fn status_area_shows_validation_problems_inline() {
    let _reset = SeamReset::new();
    let mut dialog_plan = plan(Mode::Add, Some("Sales"));
    dialog_plan.values = values(&[
        ("Server", "db"),
        ("Port", "abc"),
        ("Encrypt", "maybe"),
        ("Authentication", "other"),
    ]);
    let mut tester = ScriptedConnectionTester::new([TestOutcome::Success]);
    let mut enumerator = ScriptedEnumerator::new(Vec::<EnumerateOutcome>::new());
    let message_shown = Arc::new(Mutex::new(false));
    let message_shown_clone = Arc::clone(&message_shown);
    set_show_message_hook(move |_| {
        *message_shown_clone.lock_recover() = true;
    });
    with_dialog(
        &dialog_plan,
        &mut tester,
        &mut enumerator,
        "status_validation",
        700,
        |hwnd, state| {
            let status = state.status.get();
            let test_button = state.test.get();
            click(hwnd, TEST_ID);
            let problems: Vec<String> = {
                let model = state.model.borrow();
                model
                    .problems()
                    .iter()
                    .map(|problem| problem.message.clone())
                    .collect()
            };
            assert!(problems.len() >= 2, "multiple validation problems");
            let expected = format!("The current values are invalid.\n{}", problems.join("\n"));
            let text = normalized_text(status);
            assert_eq!(text, expected);
            let lines: Vec<&str> = text.split('\n').collect();
            assert_eq!(lines[0], "The current values are invalid.");
            assert_eq!(lines.len(), problems.len() + 1);
            for (line, problem) in lines[1..].iter().zip(problems.iter()) {
                assert_eq!(line, problem);
            }
            assert!(
                !*message_shown.lock_recover(),
                "no message box for validation"
            );
            assert!(!state.done.get());
            // SAFETY: hwnd is live.
            assert_ne!(unsafe { IsWindow(hwnd) }, 0);
            // SAFETY: the test button is a live child of hwnd.
            assert_ne!(unsafe { IsWindowEnabled(test_button) }, 0);
        },
    );
}

#[test]
fn status_area_grows_for_long_text_and_scrolls_past_the_max() {
    let _reset = SeamReset::new();
    let mut dialog_plan = plan(Mode::Add, Some("Sales"));
    dialog_plan.values = values(&[("Server", "db")]);
    let long_message = (0..30)
        .map(|index| format!("line {index}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut tester = ScriptedConnectionTester::new([
        TestOutcome::Success,
        TestOutcome::Failed {
            sql_state: None,
            message: long_message.clone(),
        },
    ]);
    let mut enumerator = ScriptedEnumerator::new(Vec::<EnumerateOutcome>::new());
    with_dialog(
        &dialog_plan,
        &mut tester,
        &mut enumerator,
        "status_grow",
        700,
        |hwnd, state| {
            let status = state.status.get();
            click(hwnd, TEST_ID);
            let line_height = state.line_height.get();
            let short_height = state.status_height.get();
            assert_eq!(
                short_height, CONTROL_HEIGHT,
                "short status keeps the control height"
            );
            let short_client = client_size(hwnd).1;
            let short_page = state.field_page.get();
            assert_eq!(short_client, state.button_y.get() + CONTROL_HEIGHT + MARGIN);
            assert_eq!(short_client, WINDOW_CLIENT_HEIGHT);
            let status_rect = relative_rect(hwnd, status);
            assert_eq!(status_rect.top, state.status_top.get());
            assert_eq!(status_rect.bottom, state.status_top.get() + short_height);
            assert!(state.status_top.get() + short_height <= state.button_y.get());
            let button_rect = relative_rect(hwnd, state.terminal.get());
            assert!(status_rect.bottom <= button_rect.top);

            click(hwnd, TEST_ID);
            let long_height = state.status_height.get();
            assert_eq!(long_height, MAX_STATUS_LINES * line_height);
            assert!(long_height > short_height);
            let long_client = client_size(hwnd).1;
            assert_eq!(long_client, short_client, "window height stays fixed");
            assert_eq!(long_client, state.button_y.get() + CONTROL_HEIGHT + MARGIN);
            assert!(
                state.field_page.get() < short_page,
                "growing status takes space from the field page"
            );
            assert_ne!(style_of(status) & WS_VSCROLL, 0, "scrollable past the max");
            let expected = format!("Connection failed: {long_message}");
            assert_eq!(normalized_text(status), expected);
            let status_rect = relative_rect(hwnd, status);
            assert_eq!(status_rect.top, state.status_top.get());
            assert_eq!(status_rect.bottom, state.status_top.get() + long_height);
            assert!(state.status_top.get() + long_height <= state.button_y.get());
            let button_rect = relative_rect(hwnd, state.terminal.get());
            assert!(status_rect.bottom <= button_rect.top);
        },
    );
}

#[test]
fn status_scrollbar_clears_when_a_long_status_shrinks_back() {
    let _reset = SeamReset::new();
    let mut dialog_plan = plan(Mode::Add, Some("Sales"));
    dialog_plan.values = values(&[("Server", "db")]);
    let long_message = (0..30)
        .map(|index| format!("line {index}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut tester = ScriptedConnectionTester::new([
        TestOutcome::Failed {
            sql_state: None,
            message: long_message,
        },
        TestOutcome::Success,
    ]);
    let mut enumerator = ScriptedEnumerator::new(Vec::<EnumerateOutcome>::new());
    with_dialog(
        &dialog_plan,
        &mut tester,
        &mut enumerator,
        "status_scrollbar_clears",
        700,
        |hwnd, state| {
            let status = state.status.get();
            let line_height = state.line_height.get();
            click(hwnd, TEST_ID);
            let long_height = MAX_STATUS_LINES * line_height;
            assert_eq!(state.status_height.get(), long_height);
            assert_ne!(style_of(status) & WS_VSCROLL, 0, "long status scrollable");
            let long_rect = relative_rect(hwnd, status);
            assert_eq!(long_rect.bottom - long_rect.top, long_height);
            let long_client = client_size(hwnd).1;
            let long_page = state.field_page.get();

            click(hwnd, TEST_ID);
            assert_eq!(normalized_text(status), "Connection succeeded.");
            assert_eq!(
                state.status_height.get(),
                CONTROL_HEIGHT,
                "short status row shrinks back"
            );
            assert_eq!(
                style_of(status) & WS_VSCROLL,
                0,
                "short status clears WS_VSCROLL"
            );
            let short_rect = relative_rect(hwnd, status);
            assert_eq!(short_rect.top, state.status_top.get());
            assert_eq!(short_rect.bottom - short_rect.top, CONTROL_HEIGHT);
            let short_client = client_size(hwnd).1;
            assert_eq!(short_client, long_client, "window height stays fixed");
            assert_eq!(short_client, WINDOW_CLIENT_HEIGHT);
            assert!(
                state.field_page.get() > long_page,
                "shrinking status returns space to the field page"
            );
            assert_eq!(short_client, state.button_y.get() + CONTROL_HEIGHT + MARGIN);
        },
    );
}

#[test]
fn controls_share_height_and_edge_treatment() {
    let _reset = SeamReset::new();
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &dialog_plan,
        &mut tester,
        &mut enumerator,
        "control_heights",
        700,
        |hwnd, state| {
            let controls = state.controls.borrow().clone();
            for control in &controls {
                let input_rect = relative_rect(hwnd, control.input);
                let input_height = input_rect.bottom - input_rect.top;
                let style = style_of(control.input);
                let exstyle = ex_style_of(control.input);
                match control.kind {
                    ControlKind::Checkbox => {
                        assert_eq!(input_height, CONTROL_HEIGHT);
                    }
                    ControlKind::Dropdown => {
                        assert_eq!(
                            input_height, CONTROL_HEIGHT,
                            "closed combo matches the edit control height"
                        );
                        // SAFETY: the combo is a live child of hwnd.
                        let closed =
                            unsafe { SendMessageW(control.input, CB_GETITEMHEIGHT, usize::MAX, 0) }
                                as i32;
                        assert_eq!(closed, COMBO_SELECTION_HEIGHT);
                        assert_ne!(style & WS_BORDER, 0);
                        assert_eq!(exstyle & WS_EX_CLIENTEDGE, 0);
                    }
                    _ => {
                        assert_eq!(input_height, CONTROL_HEIGHT);
                        assert_ne!(style & WS_BORDER, 0);
                        assert_eq!(exstyle & WS_EX_CLIENTEDGE, 0);
                    }
                }
                if !control.label.is_null() {
                    let label_rect = relative_rect(hwnd, control.label);
                    assert_eq!(label_rect.top, input_rect.top);
                    assert_eq!(label_rect.bottom, input_rect.bottom);
                    assert_eq!(
                        label_rect.top + label_rect.bottom,
                        input_rect.top + input_rect.bottom,
                        "label vertically centered against input"
                    );
                }
            }
            let name_edit_rect = relative_rect(hwnd, state.name_edit.get());
            let name_label_rect = relative_rect(hwnd, state.name_label.get());
            assert_eq!(name_edit_rect.bottom - name_edit_rect.top, CONTROL_HEIGHT);
            assert_eq!(name_label_rect.top, name_edit_rect.top);
            assert_eq!(name_label_rect.bottom, name_edit_rect.bottom);

            for button in [state.terminal.get(), state.cancel.get(), state.test.get()] {
                let rect = relative_rect(hwnd, button);
                assert_eq!(rect.bottom - rect.top, CONTROL_HEIGHT);
            }
        },
    );
}

#[test]
fn checkbox_carries_its_label_next_to_the_input_column() {
    let _reset = SeamReset::new();
    let dialog_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &dialog_plan,
        &mut tester,
        &mut enumerator,
        "checkbox_label",
        700,
        |hwnd, state| {
            let controls = state.controls.borrow().clone();
            let checkbox = controls
                .iter()
                .find(|control| control.kind == ControlKind::Checkbox)
                .expect("bool field");
            assert!(checkbox.label.is_null(), "no separate STATIC label");
            assert_eq!(class_name_of(checkbox.input), "Button");
            let style = style_of(checkbox.input);
            assert_eq!(style & BS_TYPEMASK, BS_AUTOCHECKBOX);
            assert_ne!(style & WS_TABSTOP, 0);
            assert_eq!(normalized_text(checkbox.input), "Encrypt");
            let rect = relative_rect(hwnd, checkbox.input);
            assert_eq!(rect.left, state.input_x.get());
            assert_eq!(
                rect.left,
                MARGIN + state.label_column_width.get() + LABEL_GAP
            );
            assert_eq!(rect.bottom - rect.top, CONTROL_HEIGHT);
            // SAFETY: the checkbox is a live child of hwnd.
            assert_ne!(unsafe { IsWindowEnabled(checkbox.input) }, 0);
        },
    );

    let mut disabled_plan = plan(Mode::Add, Some("Sales"));
    disabled_plan.required_only = true;
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &disabled_plan,
        &mut tester,
        &mut enumerator,
        "checkbox_disabled",
        700,
        |_hwnd, state| {
            let controls = state.controls.borrow().clone();
            let checkbox = controls
                .iter()
                .find(|control| control.kind == ControlKind::Checkbox)
                .expect("bool field");
            // SAFETY: the checkbox is a live child of the dialog.
            assert_eq!(unsafe { IsWindowEnabled(checkbox.input) }, 0);
        },
    );
}

#[test]
fn single_group_hides_the_tab_control_and_multi_group_shows_a_page() {
    let _reset = SeamReset::new();
    let shipped = schema::Schema::parse(include_str!("../../../../../config/setup-schema.json"))
        .expect("shipped schema");
    let mut single_plan = plan(Mode::Add, Some("Sales"));
    single_plan.schema = shipped;
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &single_plan,
        &mut tester,
        &mut enumerator,
        "single_group",
        700,
        |hwnd, state| {
            let tab = state.tab.get();
            assert!(!is_visible(tab), "single group hides the tab control");
            assert_eq!(state.tab_height.get(), 0);
            assert_eq!(state.page_top.get(), MARGIN);
            let name_edit_rect = relative_rect(hwnd, state.name_edit.get());
            assert_eq!(name_edit_rect.top, MARGIN);
            let controls = state.controls.borrow().clone();
            let first_input = relative_rect(hwnd, controls[0].input);
            assert_eq!(first_input.top, MARGIN + NAME_HEIGHT + PADDING);
        },
    );

    let multi_plan = plan(Mode::Add, Some("Sales"));
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &multi_plan,
        &mut tester,
        &mut enumerator,
        "multi_group",
        700,
        |hwnd, state| {
            let tab = state.tab.get();
            assert!(is_visible(tab), "multi group shows the tab control");
            assert_eq!(state.tab_height.get(), TAB_HEIGHT);
            assert_eq!(state.page_top.get(), MARGIN + TAB_HEIGHT + MARGIN);
            let tab_rect = relative_rect(hwnd, tab);
            let mut display = RECT {
                left: tab_rect.left,
                top: tab_rect.top,
                right: tab_rect.right,
                bottom: tab_rect.bottom,
            };
            // SAFETY: tab is live and display is a valid in/out rect.
            unsafe {
                SendMessageW(tab, TCM_ADJUSTRECT, 0, &mut display as *mut RECT as LPARAM);
            }
            let width = client_size(hwnd).0;
            assert!(display.left <= MARGIN, "display left encloses page");
            assert!(
                display.right >= width - MARGIN,
                "display right encloses page"
            );
            assert!(
                display.top <= state.page_top.get(),
                "display top encloses page"
            );
            assert!(
                display.bottom >= state.field_top.get() + state.field_page.get(),
                "display bottom encloses field page"
            );
            let name_edit_rect = relative_rect(hwnd, state.name_edit.get());
            assert!(name_edit_rect.left >= display.left && name_edit_rect.right <= display.right);
            assert!(name_edit_rect.top >= display.top && name_edit_rect.bottom <= display.bottom);
            let controls = state.controls.borrow().clone();
            for control in &controls {
                let rect = relative_rect(hwnd, control.input);
                assert!(rect.left >= display.left && rect.right <= display.right);
                if rect.top < 0 {
                    continue;
                }
                assert!(rect.top >= display.top);
                let bottom = if control.kind == ControlKind::Dropdown {
                    rect.top + CONTROL_HEIGHT
                } else {
                    rect.bottom
                };
                assert!(bottom <= display.bottom);
            }

            let first_client = client_size(hwnd).1;
            let first_page = state.field_page.get();
            // SAFETY: tab and hwnd are live; the header outlives the
            // synchronous message.
            unsafe {
                SendMessageW(tab, TCM_SETCURSEL, 1, 0);
                let mut header: NMHDR = std::mem::zeroed();
                header.code = TCN_SELCHANGE;
                SendMessageW(hwnd, WM_NOTIFY, 0, &header as *const NMHDR as LPARAM);
            }
            let second_client = client_size(hwnd).1;
            let second_page = state.field_page.get();
            assert_eq!(state.model.borrow().active_tab(), 1);
            assert_eq!(
                second_page, first_page,
                "field page fills the fixed window height"
            );
            assert_eq!(
                second_client, first_client,
                "window height stays fixed across tabs"
            );
            assert_eq!(second_client, WINDOW_CLIENT_HEIGHT);
            assert_eq!(
                second_client,
                state.button_y.get() + CONTROL_HEIGHT + MARGIN
            );
        },
    );
}

#[test]
fn auth_dropdown_rebuilds_credential_fields() {
    let _reset = SeamReset::new();
    let mut auth_plan = plan(Mode::Add, Some("Sales"));
    auth_plan.schema = schema::Schema::parse(super::super::tests::AUTH_SCHEMA).expect("schema");
    let (mut tester, mut enumerator) = scripted();
    with_dialog(
        &auth_plan,
        &mut tester,
        &mut enumerator,
        "auth_rebuild",
        700,
        |hwnd, state| {
            let before_height = client_size(hwnd).1;
            let controls = state.controls.borrow().clone();
            let keys: Vec<String> = controls.iter().map(|control| control.key.clone()).collect();
            assert_eq!(keys, vec!["Server", "Port", "AuthType"]);
            let auth = controls
                .iter()
                .find(|control| control.key == "AuthType")
                .expect("auth combo");
            // SAFETY: the combo and hwnd are live; WM_COMMAND is
            // synchronous.
            unsafe {
                SendMessageW(auth.input, CB_SETCURSEL, 1, 0);
                SendMessageW(
                    hwnd,
                    WM_COMMAND,
                    ((CBN_SELCHANGE as usize) << 16) | auth.id as usize,
                    auth.input as LPARAM,
                );
            }
            let controls = state.controls.borrow().clone();
            let keys: Vec<String> = controls.iter().map(|control| control.key.clone()).collect();
            assert_eq!(keys, vec!["Server", "Port", "AuthType", "UID", "PWD"]);
            let auth = controls
                .iter()
                .find(|control| control.key == "AuthType")
                .expect("rebuilt auth combo");
            // SAFETY: the rebuilt combo is a live child of hwnd.
            let selected = unsafe { SendMessageW(auth.input, CB_GETCURSEL, 0, 0) };
            assert_eq!(selected, 1);
            assert_eq!(state.model.borrow().auth_type(), "User/Password");
            let after_height = client_size(hwnd).1;
            assert_eq!(after_height, before_height, "window height stays fixed");
            assert_eq!(after_height, WINDOW_CLIENT_HEIGHT);
        },
    );
}
