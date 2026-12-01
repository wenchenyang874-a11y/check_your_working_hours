//! 输入法控制：登录面板打开期间摘掉窗口的输入法上下文，关闭后恢复。
//!
//! 原理：`ImmAssociateContextEx(hwnd, NULL, 0)` 会把输入法上下文从窗口上摘下来，
//! 此时该窗口内的文本框收不到输入法的组词，按键直接以字符进入。
//! 比 `ImmSetConversionStatus` 可靠，因为后者对 TSF 架构的输入法无效。

#[cfg(windows)]
mod imp {
    type Hwnd = isize;
    type Himc = isize;

    #[link(name = "imm32")]
    extern "system" {
        fn ImmGetContext(hwnd: Hwnd) -> Himc;
        fn ImmReleaseContext(hwnd: Hwnd, himc: Himc) -> i32;
        fn ImmAssociateContextEx(hwnd: Hwnd, himc: Himc, flags: u32) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> Hwnd;
    }

    // IACE_DEFAULT：恢复系统默认的输入法上下文
    const IACE_DEFAULT: u32 = 0x0010;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 按窗口标题找到自己的主窗口
    fn own_window() -> Hwnd {
        unsafe { FindWindowW(std::ptr::null(), wide("工时记录").as_ptr()) }
    }

    /// 当前窗口是否挂着输入法上下文
    pub fn context_state() -> String {
        unsafe {
            let hwnd = own_window();
            if hwnd == 0 {
                return "找不到窗口".to_string();
            }
            let himc = ImmGetContext(hwnd);
            if himc == 0 {
                "无上下文".to_string()
            } else {
                ImmReleaseContext(hwnd, himc);
                format!("有上下文({himc})")
            }
        }
    }

    /// 摘除/恢复输入法上下文，返回可记录的诊断信息
    pub fn set_enabled(enabled: bool) -> String {
        unsafe {
            let hwnd = own_window();
            if hwnd == 0 {
                return "按标题没找到窗口".to_string();
            }
            let flags = if enabled { IACE_DEFAULT } else { 0 };
            let ok = ImmAssociateContextEx(hwnd, 0, flags);
            // 摘除后上下文应为 0，恢复后应非 0，用来确认真的生效了
            let himc = ImmGetContext(hwnd);
            let ctx = if himc == 0 {
                "无上下文".to_string()
            } else {
                ImmReleaseContext(hwnd, himc);
                format!("有上下文({himc})")
            };
            format!(
                "hwnd={hwnd} {} 返回={ok} 当前={ctx}",
                if enabled { "恢复输入法" } else { "摘除输入法" }
            )
        }
    }
}

#[cfg(windows)]
pub use imp::{context_state, set_enabled};

#[cfg(not(windows))]
pub fn set_enabled(_enabled: bool) -> String {
    String::new()
}

#[cfg(not(windows))]
pub fn context_state() -> String {
    String::new()
}
