//! Takes a standalone Win key for PixelPerch's Start panel.
//!
//! The key is held back only until another key proves it is a shortcut. In
//! that case the hook puts Win back into the input stream and Windows keeps
//! handling the chord normally.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, VK_CONTROL, VK_LWIN,
    VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, PostMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLKHF_UP, WM_KEYDOWN,
    WM_SYSKEYDOWN,
};

use crate::events::WM_APP_START;
use crate::taskbar::numkeys::take_pending_win_digit;
use crate::window::keyhook::KeyHook;

static TARGET: AtomicIsize = AtomicIsize::new(0);
static PENDING: AtomicBool = AtomicBool::new(false);
static CHORD: AtomicBool = AtomicBool::new(false);
pub struct StartKeys {
    _hook: KeyHook,
}

impl StartKeys {
    pub fn start(target: HWND) -> Result<Self, String> {
        TARGET.store(target.0 as isize, Ordering::Relaxed);
        let hook = KeyHook::start("start-keys-hook", hook_proc)?;
        Ok(Self { _hook: hook })
    }
}

fn down(vk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(i32::from(vk.0)) < 0 }
}

fn other_modifier_down() -> bool {
    down(VK_CONTROL) || down(VK_MENU) || down(VK_SHIFT)
}

fn put_win_back() {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_LWIN,
                ..Default::default()
            },
        },
    };
    unsafe {
        let _ = SendInput(&[input], size_of::<INPUT>() as i32);
    }
}

unsafe extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        if k.flags.0 & LLKHF_INJECTED.0 == 0 {
            let up = k.flags.0 & LLKHF_UP.0 != 0;
            let is_win = matches!(k.vkCode, 0x5B | 0x5C);
            if is_win && !up && !other_modifier_down() {
                PENDING.store(true, Ordering::Relaxed);
                CHORD.store(false, Ordering::Relaxed);
                return LRESULT(1);
            }
            if PENDING.load(Ordering::Relaxed) && !is_win && !up {
                if matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
                    CHORD.store(true, Ordering::Relaxed);
                    if take_pending_win_digit(k.vkCode) {
                        return LRESULT(1);
                    }
                    PENDING.store(false, Ordering::Relaxed);
                    put_win_back();
                }
            }
            if is_win && up && PENDING.swap(false, Ordering::Relaxed) {
                if !CHORD.swap(false, Ordering::Relaxed) {
                    let target = HWND(TARGET.load(Ordering::Relaxed) as *mut _);
                    unsafe {
                        let _ = PostMessageW(Some(target), WM_APP_START, WPARAM(0), LPARAM(0));
                    }
                }
                // The matching Win press was never passed to Windows.
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}
