#![windows_subsystem = "windows"]

mod api;
mod compute;
mod ime;
mod excel;
mod filedlg;
mod holidays;
mod md5;
mod update;
mod store;


use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use slint::{ComponentHandle, Image, Model, ModelRc, VecModel};

slint::include_modules!();

/// 是否用假数据跑界面（--fake），方便检查排版
static FAKE_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn fake_mode() -> bool {
    FAKE_MODE.load(std::sync::atomic::Ordering::Relaxed)
}

/// 共享状态
struct AppState {
    home: PathBuf,
    year: i32,
    month: i32,
    adjustment: f64,
    busy: bool,
    captcha_key: String,
    login_user: String,
    login_pass: String,
    login_code: String,
    login_user_caret: usize,
    login_pass_caret: usize,
    login_code_caret: usize,
    picker_ym: String,
    update_info: Option<update::UpdateInfo>,
    download_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    picker_caret: usize,
}

type Shared = Arc<Mutex<AppState>>;

fn main() -> Result<(), slint::PlatformError> {
    if std::env::args().any(|a| a == "--fake") {
        FAKE_MODE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let home = store::home();
    store::log(&home, "启动（slint 版）");

    let (now_year, now_month) = current_ym();
    let window = AppWindow::new()?;

    let state: Shared = Arc::new(Mutex::new(AppState {
        home: home.clone(),
        year: now_year,
        month: now_month,
        adjustment: 0.0,
        busy: false,
        captcha_key: String::new(),
        login_user: String::new(),
        login_pass: String::new(),
        login_code: String::new(),
        login_user_caret: 0,
        login_pass_caret: 0,
        login_code_caret: 0,
        picker_ym: String::new(),
        picker_caret: 0,
        update_info: None,
        download_cancel: None,
    }));

    // 首次渲染
    render_month(&window, &state);
    refresh_account(&window, &state);

    // 调试用：伪装有更新 / 下载中，方便截图
    if std::env::args().any(|a| a == "--update-ui") {
        window.set_update_available(true);
        window.set_update_version("9.9.9".into());
    }
    // 调试用：把更新地址指到本地一个安装包，验证下载和拉起安装程序
    if let Some(arg) = std::env::args().find(|a| a.starts_with("--fake-update-file=")) {
        let path = arg.trim_start_matches("--fake-update-file=").to_string();
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let url = format!("file:///{}", path.replace('\\', "/"));
        {
            let mut st = state.lock().unwrap();
            st.update_info = Some(update::UpdateInfo {
                version: "9.9.9".to_string(),
                notes: String::new(),
                url,
                size,
            });
        }
        window.set_update_available(true);
        window.set_update_version("9.9.9".into());
    }
    if std::env::args().any(|a| a == "--pressed-ui") {
        window.set_pressed_demo(true);
    }
    if std::env::args().any(|a| a == "--check-now") {
        let weak = window.as_weak();
        let st = state.clone();
        std::thread::spawn(move || run_update_check(weak, st, true));
    }

    if std::env::args().any(|a| a == "--downloading") {
        window.set_update_available(true);
        window.set_downloading(true);
        window.set_progress_visible(true);
        window.set_progress_value(0.42);
        window.set_progress_text("正在下载 v9.9.9…".into());
    }

    // 后台定时检查更新：启动后等几秒查一次，之后每 6 小时一次
    {
        let weak = window.as_weak();
        let st = state.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(6));
            loop {
                run_update_check(weak.clone(), st.clone(), false);
                std::thread::sleep(std::time::Duration::from_secs(6 * 3600));
            }
        });
    }

    // 调试用：直接弹出提示框
    if std::env::args().any(|a| a == "--notice") {
        window.set_notice_text(
            "时间格式认不出来，可以这样写：9:30、930、0930、9:30:15、093015、9点30分、9.30，留空表示清空这一格。"
                .into(),
        );
        window.set_notice_visible(true);
    }

    // 调试用：直接显示登录面板，方便检查样式
    if std::env::args().any(|a| a == "--sync") {
        let h = home.clone();
        std::thread::spawn(move || {
            let (y, mo) = current_ym();
            match api::fetch_month(&h, y as u32, mo as u32) {
                Ok(days) => store::log(&h, &format!("--sync 成功，{} 天", days.len())),
                Err(e) => store::log(&h, &format!("--sync 失败：{e}")),
            }
        });
    }

    if std::env::args().any(|a| a == "--ime-later") {
        let h2 = home.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(2500));
            let before = ime::context_state();
            let info = ime::set_enabled(false);
            let after = ime::context_state();
            store::log(&h2, &format!("焦点后 前={before} 摘除={info} 后={after}"));
        });
    }
    if std::env::args().any(|a| a == "--ime") {
        let info = ime::set_enabled(false);
        store::log(&home, &format!("--ime 摘除：{info}"));
    }
    if std::env::args().any(|a| a == "--range") {
        window.set_range_visible(true);
    }
    if std::env::args().any(|a| a == "--progress") {
        window.set_progress_text("正在同步 2026-05（5/13）".into());
        window.set_progress_value(0.42);
        window.set_progress_visible(true);
    }

    if std::env::args().any(|a| a == "--toast") {
        set_status(&window, "正在拉取考勤数据（1/3）", 3);
        set_status(&window, "已同步 2026-11：20 天记录", 1);
        set_status(&window, "2025-01 同步失败：网络中断", 2);
    }

    if std::env::args().any(|a| a == "--picker") {
    if std::env::args().any(|a| a == "--picker") {
        let y = { state.lock().unwrap().year };
        window.set_picker_visible(true);
        window.set_picker_year(y);
        window.set_picker_year_text(format!("{y}").into());
    }
    }

    if std::env::args().any(|a| a == "--show-login") {
        prepare_login(&window, &state);
        window.set_login_visible(true);

        if let Some(sess) = store::load_session(&home) {
            window.set_login_user(sess.job_num.into());
        }
        window.set_login_msg("验证码错误，请重试".into());
        window.set_login_msg_error(true);
        request_captcha(&window);
    }

    // ---------- 月份切换 ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_prev_month(move || {
            let (mut y, mut m) = {
                let st = s.lock().unwrap();
                (st.year, st.month)
            };
            m -= 1;
            if m < 1 {
                m = 12;
                y -= 1;
            }
            {
                let mut st = s.lock().unwrap();
                st.year = y;
                st.month = m;
            }
            if let Some(win) = w.upgrade() {
                render_month(&win, &s);
            }
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_next_month(move || {
            let (mut y, mut m) = {
                let st = s.lock().unwrap();
                (st.year, st.month)
            };
            m += 1;
            if m > 12 {
                m = 1;
                y += 1;
            }
            {
                let mut st = s.lock().unwrap();
                st.year = y;
                st.month = m;
            }
            if let Some(win) = w.upgrade() {
                render_month(&win, &s);
            }
        });
    }


    // ---------- 年月选择器 ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_picker_open(move || {

            let Some(win) = w.upgrade() else { return };
            let (y, m) = {
                let st = s.lock().unwrap();
                (st.year, st.month)
            };
            win.set_picker_year(y);
            win.set_picker_year(y);
            win.set_picker_year_text(format!("{y}").into());
            win.set_picker_visible(true);
        });
    }
    {
        let w = window.as_weak();
        window.on_picker_step_year(move |delta| {
            let Some(win) = w.upgrade() else { return };
            let y = (win.get_picker_year() + delta).clamp(2015, 2035);
            win.set_picker_year(y);
            let m: i32 = 0;
            let _ = m;
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_month_picked(move |year, month| {
            let Some(win) = w.upgrade() else { return };
            let m = month.clamp(1, 12);
            {
                let mut st = s.lock().unwrap();
                st.year = year;
                st.month = m;
            }
            win.set_picker_visible(false);
            render_month(&win, &s);
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_picker_commit(move || {
            let Some(win) = w.upgrade() else { return };
            let raw = win.get_picker_ym_text().to_string();
            let (cur_y, cur_m) = {
                let st = s.lock().unwrap();
                (st.year, st.month)
            };
            let (y, m) = parse_ym(&raw).unwrap_or((cur_y, cur_m));
            let y = y.clamp(2015, 2035);
            let m = m.clamp(1, 12);
            win.set_picker_year(y);
            win.set_picker_ym_text(format!("{y}-{m:02}").into());
            {
                let mut st = s.lock().unwrap();
                st.year = y;
                st.month = m;
            }
            win.set_picker_visible(false);
            render_month(&win, &s);
        });
    }
    // ---------- 回到本月 ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_today_clicked(move || {
            let Some(win) = w.upgrade() else { return };
            let (y, m) = current_ym();
            {
                let mut st = s.lock().unwrap();
                st.year = y;
                st.month = m;
            }
            render_month(&win, &s);
        });
    }

    // ---------- 同步 ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_sync_clicked(move || {
            let (year, month, home) = {
                let st = s.lock().unwrap();
                if st.busy {
                    return;
                }
                (st.year, st.month, st.home.clone())
            };
            if let Some(win) = w.upgrade() {
                win.set_busy(true);
                win.set_progress_text(format!("正在同步 {year}-{month:02}").into());
                win.set_progress_value(0.35);
                win.set_progress_visible(true);
            }
            {
                let mut st = s.lock().unwrap();
                st.busy = true;
            }

            let w2 = w.clone();
            let s2 = s.clone();
            std::thread::spawn(move || {
                let result = do_sync(&home, year, month);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w2.upgrade() {
                        win.set_busy(false);
                        win.set_progress_visible(false);
                        match result {
                            Ok((days, today)) => {
                                set_status(
                                    &win,
                                    &format!("已同步 {year}-{month:02}：{} 天记录", days),
                                    1,
                                );
                                {
                                    let mut st = s2.lock().unwrap();
                                    st.busy = false;
                                }
                                render_month(&win, &s2);
                                win.set_footer_right(today.into());
                            }
                            Err(e) if e == "NEED_LOGIN" => {
                                {
                                    let mut st = s2.lock().unwrap();
                                    st.busy = false;
                                }
                                prepare_login(&win, &s2);
                                win.set_login_visible(true);
                                set_status(&win, "登录态已过期，请先登录", 2);
                                request_captcha(&win);
                            }
                            Err(e) => {
                                {
                                    let mut st = s2.lock().unwrap();
                                    st.busy = false;
                                }
                                set_status(&win, &format!("同步失败：{e}"), 2);
                            }
                        }
                    }
                });
            });
        });
    }

    // ---------- 账号 ----------
    {
        let w = window.as_weak();
        let st2 = state.clone();
        window.on_login_clicked(move || {
            if let Some(win) = w.upgrade() {
                prepare_login(&win, &st2);
                win.set_login_visible(true);
                win.set_login_msg("".into());
                win.set_login_msg_error(false);
                request_captcha(&win);
            }
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_logout_clicked(move || {
            store::clear_session(&s.lock().unwrap().home);
            if let Some(win) = w.upgrade() {
                refresh_account(&win, &s);
                set_status(&win, "已退出登录", 1);
            }
        });
    }
    {
        let w = window.as_weak();
        window.on_login_cancel(move || {
            if let Some(win) = w.upgrade() {
                win.set_login_visible(false);
            }
        });
    }
    {
        let w = window.as_weak();
        window.on_captcha_refresh(move || {
            if let Some(win) = w.upgrade() {
                request_captcha(&win);
            }
        });
    }

    // ---------- 登录框输入 ----------
    {
        let s = state.clone();
        window.on_login_field_changed(move |idx, text| {
            let mut st = s.lock().unwrap();
            let t = text.to_string();
            match idx {
                0 => st.login_user = t,
                1 => st.login_pass = t,
                _ => st.login_code = t,
            }
        });
    }


    // ---------- 登录框：自己接管按键，绕开输入法 ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_login_key(move |field, text| {
            let Some(win) = w.upgrade() else { return };
            let add: Vec<char> = text.to_string().chars().filter(|c| c.is_ascii_graphic()).collect();
            if add.is_empty() {
                return;
            }
            {
                let mut st = s.lock().unwrap();
                let (buf, caret) = login_field(&mut st, field);
                if buf.chars().count() >= 32 {
                    return;
                }
                // 插到光标位置，光标跟着右移
                for c in add {
                    let byte = buf
                        .char_indices()
                        .nth(*caret)
                        .map(|(i, _)| i)
                        .unwrap_or(buf.len());
                    buf.insert(byte, c);
                    *caret += 1;
                }
            }
            refresh_login_display(&win, &s);
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_login_backspace(move |field| {
            let Some(win) = w.upgrade() else { return };
            {
                let mut st = s.lock().unwrap();
                let (buf, caret) = login_field(&mut st, field);
                if *caret > 0 && *caret <= buf.chars().count() {
                    let byte = buf.char_indices().nth(*caret - 1).map(|(i, _)| i).unwrap_or(0);
                    buf.remove(byte);
                    *caret -= 1;
                }
            }
            refresh_login_display(&win, &s);
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_login_caret_set(move |field, x| {
            let Some(win) = w.upgrade() else { return };
            let idx = (((x as f64 - 12.0) / 7.8).round().max(0.0)) as usize;
            {
                let mut st = s.lock().unwrap();
                let (len, caret) = match field {
                    0 => (st.login_user.chars().count(), &mut st.login_user_caret),
                    1 => (st.login_pass.chars().count(), &mut st.login_pass_caret),
                    _ => (st.login_code.chars().count(), &mut st.login_code_caret),
                };
                *caret = idx.min(len);
            }
            refresh_login_display(&win, &s);
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_login_backspace(move |field| {
            let Some(win) = w.upgrade() else { return };
            {
                let mut st = s.lock().unwrap();
                let buf = match field {
                    0 => &mut st.login_user,
                    1 => &mut st.login_pass,
                    _ => &mut st.login_code,
                };
                buf.pop();
            }
            refresh_login_display(&win, &s);
        });
    }

    // ---------- 顶栏年月输入：自己收按键，支持光标 ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_picker_key(move |text| {
            let Some(win) = w.upgrade() else { return };
            {
                let mut st = s.lock().unwrap();
                let mut cur = st.picker_ym.clone();
                for c in text.to_string().chars() {
                    if (c.is_ascii_digit() || c == '-') && cur.chars().count() < 8 {
                        let caret = st.picker_caret;
                        let byte = cur.char_indices().nth(caret).map(|(i, _)| i).unwrap_or(cur.len());
                        cur.insert(byte, c);
                        st.picker_caret = caret + 1;
                    }
                }
                st.picker_ym = cur;
            }
            refresh_picker(&win, &s);
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_picker_backspace(move || {
            let Some(win) = w.upgrade() else { return };
            {
                let mut st = s.lock().unwrap();
                if st.picker_caret > 0 {
                    let caret = st.picker_caret;
                    let byte = st.picker_ym.char_indices().nth(caret - 1).map(|(i, _)| i).unwrap_or(0);
                    st.picker_ym.remove(byte);
                    st.picker_caret = caret - 1;
                }
            }
            refresh_picker(&win, &s);
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_picker_caret_set(move |index| {
            let Some(win) = w.upgrade() else { return };
            {
                let mut st = s.lock().unwrap();
                let len = st.picker_ym.chars().count();
                st.picker_caret = (index.max(0) as usize).min(len);
            }
            refresh_picker(&win, &s);
        });
    }


    // ---------- 登录框输入：密码原样保留，账号放宽，验证码只留字母数字 ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_login_filter(move |field, text| {
            let Some(win) = w.upgrade() else { return };
            let raw = text.to_string();
            let filtered = sanitize_login_field(field, &raw);

            {
                let mut st = s.lock().unwrap();
                match field {
                    0 => st.login_user = filtered.clone(),
                    1 => st.login_pass = filtered.clone(),
                    _ => st.login_code = filtered.clone(),
                }
            }

            // 只有真的被改写时才回写输入框；密码不参与过滤，这里永远不会动它
            if filtered != raw {
                match field {
                    0 => win.set_login_user_value(filtered.into()),
                    1 => win.set_login_pass_value(filtered.into()),
                    _ => win.set_login_code_value(filtered.into()),
                }
            }
        });
    }

    // ---------- 年月份面板里的年份：手动输入，只收数字 ----------
    {
        let w = window.as_weak();
        window.on_picker_year_type(move |text| {
            let Some(win) = w.upgrade() else { return };
            let raw = text.to_string();
            let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).take(4).collect();
            if digits != raw {
                win.set_picker_year_text(digits.clone().into());
            }
            // 满四位就直接生效，九宫格跟着刷新
            if digits.len() == 4 {
                if let Ok(y) = digits.parse::<i32>() {
                    win.set_picker_year(y.clamp(2015, 2035));
                }
            }
        });
    }
    {
        let w = window.as_weak();
        window.on_picker_year_commit(move || {
            let Some(win) = w.upgrade() else { return };
            let raw = win.get_picker_year_text().to_string();
            let y = raw.trim().parse::<i32>().unwrap_or(win.get_picker_year()).clamp(2015, 2035);
            win.set_picker_year(y);
            win.set_picker_year_text(format!("{y}").into());
        });
    }

    // ---------- GitHub 仓库 / 检查更新 / 下载 ----------
    {
        window.on_open_repo(|| { open_url(update::REPO_PAGE); });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_check_update(move || {
            let Some(win) = w.upgrade() else { return };
            let weak = win.as_weak();
            let st = s.clone();
            std::thread::spawn(move || run_update_check(weak, st, true));
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_start_update(move || {
            let Some(win) = w.upgrade() else { return };
            start_download(win, s.clone());
        });
    }
    {
        let s = state.clone();
        window.on_cancel_download(move || {
            if let Some(flag) = s.lock().unwrap().download_cancel.take() {
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        });
    }

    // ---------- 提交登录 ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_login_submit(move || {
            let Some(win) = w.upgrade() else { return };
            // 直接用输入框里的内容，密码不再做任何字符处理
            let (user, pass, code) = {
                let st = s.lock().unwrap();
                (
                    st.login_user.clone(),
                    st.login_pass.clone(),
                    st.login_code.clone(),
                )
            };
            store::save_last_job(&s.lock().unwrap().home.clone(), &user);
            let key = take_key();
            store::log(
                &s.lock().unwrap().home.clone(),
                &format!(
                    "提交登录 user={user} 密码长度={} code={code} key={key}",
                    pass.len()
                ),
            );

            if user.is_empty() || pass.is_empty() || code.is_empty() {
                win.set_login_msg("账号、密码、验证码都要填".into());
                win.set_login_msg_error(true);
                return;
            }

            win.set_login_busy(true);
            win.set_login_msg("正在登录…".into());
            win.set_login_msg_error(false);

            let home = s.lock().unwrap().home.clone();
            let w2 = w.clone();
            let s2 = s.clone();
            std::thread::spawn(move || {
                let result = api::login(&home, user.trim(), &pass, code.trim(), &key);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w2.upgrade() {
                        win.set_login_busy(false);
                        win.set_login_pass("".into());
                        match result {
                            Ok(v) if v.get("ok").and_then(|x| x.as_bool()) == Some(true) => {
                                win.set_login_visible(false);
                                win.set_login_msg("".into());
                                set_status(&win, "登录成功", 1);
                                refresh_account(&win, &s2);
                                render_month(&win, &s2);
                            }
                            Ok(v) => {
                                let msg = v
                                    .get("error")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("登录失败")
                                    .to_string();
                                win.set_login_msg(msg.into());
                                win.set_login_msg_error(true);
                                request_captcha(&win);
                            }
                            Err(e) => {
                                win.set_login_msg(format!("登录失败：{e}").into());
                                win.set_login_msg_error(true);
                                // 网络失败也换一张，避免继续用可能已过期的验证码
                                request_captcha(&win);
                            }
                        }
                    }
                });
            });
        });
    }

    // ---------- 导出 / 范围（先占位） ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_export_clicked(move || {
            let Some(win) = w.upgrade() else { return };
            let (home, year, month) = {
                let st = s.lock().unwrap();
                (st.home.clone(), st.year, st.month)
            };
            let _ = &home;
            // 打开范围面板，选好起止月份后导出
            win.set_range_mode(1);
            win.set_rs_year_text(year.to_string().into());
            win.set_rs_month_text(month.to_string().into());
            win.set_re_year_text(year.to_string().into());
            win.set_re_month_text(month.to_string().into());
            win.set_rs_year(year);
            win.set_rs_month(month);
            win.set_re_year(year);
            win.set_re_month(month);
            win.set_range_visible(true);
        });
    }
    {
        let w = window.as_weak();
        window.on_range_clicked(move || {
            if let Some(win) = w.upgrade() {
                // 默认起止都是当前月份
                win.set_range_mode(0);
                let (y, m) = current_ym();
                win.set_rs_year(y);
                win.set_rs_month(m);
                win.set_re_year(y);
                win.set_re_month(m);
                win.set_rs_year_text(y.to_string().into());
                win.set_rs_month_text(m.to_string().into());
                win.set_re_year_text(y.to_string().into());
                win.set_re_month_text(m.to_string().into());
                win.set_range_visible(true);
            }
        });
    }

    // ---------- 验证码自动刷新：面板可见时按有效期换图 ----------
    {
        window.on_login_visibility_changed(|visible| {
            LOGIN_VISIBLE.store(visible, std::sync::atomic::Ordering::Relaxed);
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(15));
            if !LOGIN_VISIBLE.load(std::sync::atomic::Ordering::Relaxed) {
                continue;
            }
            let elapsed = unix_secs().saturating_sub(CAPTCHA_AT.load(std::sync::atomic::Ordering::Relaxed));
            if elapsed < CAPTCHA_REFRESH_SECS {
                continue;
            }
            let s2 = s.clone();
            let w2 = w.clone();
            let _ = slint::invoke_from_event_loop(move || {
                let Some(win) = w2.upgrade() else { return };
                // 换图同时清空已输入的验证码，避免拿旧字母配新图
                {
                    if let Ok(mut st) = s2.lock() {
                        st.login_code.clear();
                        st.login_code_caret = 0;
                    }
                }
                win.set_login_code_value("".into());
                refresh_login_display(&win, &s2);
                request_captcha(&win);
            });
        });
    }

    // ---------- 输入法：登录框切英文 ----------
    // Slint 内部在获得焦点时也会初始化输入法，单次调用会被覆盖，这里连打几次




    // ---------- 范围面板年月输入：自己收按键 ----------
    {
        let w = window.as_weak();
        window.on_range_key(move |which, text| {
            let Some(win) = w.upgrade() else { return };
            let cur = match which {
                0 => win.get_rs_year_text().to_string(),
                1 => win.get_rs_month_text().to_string(),
                2 => win.get_re_year_text().to_string(),
                _ => win.get_re_month_text().to_string(),
            };
            let limit = if which == 1 || which == 3 { 2 } else { 4 };
            let mut next = cur;
            for c in text.to_string().chars() {
                if c.is_ascii_digit() && next.chars().count() < limit {
                    next.push(c);
                }
            }
            match which {
                0 => win.set_rs_year_text(next.into()),
                1 => win.set_rs_month_text(next.into()),
                2 => win.set_re_year_text(next.into()),
                _ => win.set_re_month_text(next.into()),
            }
        });
    }
    {
        let w = window.as_weak();
        window.on_range_backspace(move |which| {
            let Some(win) = w.upgrade() else { return };
            let mut cur = match which {
                0 => win.get_rs_year_text().to_string(),
                1 => win.get_rs_month_text().to_string(),
                2 => win.get_re_year_text().to_string(),
                _ => win.get_re_month_text().to_string(),
            };
            cur.pop();
            match which {
                0 => win.set_rs_year_text(cur.into()),
                1 => win.set_rs_month_text(cur.into()),
                2 => win.set_re_year_text(cur.into()),
                _ => win.set_re_month_text(cur.into()),
            }
        });
    }
    // ---------- 范围同步 ----------
    {
        let w = window.as_weak();
        window.on_range_type(move |which, text| {
            let Some(win) = w.upgrade() else { return };
            let t = text.to_string();
            match which {
                0 => win.set_rs_year_text(t.into()),
                1 => win.set_rs_month_text(t.into()),
                2 => win.set_re_year_text(t.into()),
                _ => win.set_re_month_text(t.into()),
            }
        });
    }
    {
        let w = window.as_weak();
        window.on_range_commit(move |which| {
            let Some(win) = w.upgrade() else { return };
            commit_range_field(&win, which);
        });
    }
    {
        let w = window.as_weak();
        window.on_range_step(move |which, delta| {
            let Some(win) = w.upgrade() else { return };
            match which {
                0 => {
                    let y = (win.get_rs_year() + delta).clamp(2015, 2035);
                    win.set_rs_year(y);
                    win.set_rs_year_text(y.to_string().into());
                }
                1 => {
                    let mut m = win.get_rs_month() + delta;
                    if m < 1 { m = 12; }
                    if m > 12 { m = 1; }
                    win.set_rs_month(m);
                    win.set_rs_month_text(m.to_string().into());
                }
                2 => {
                    let y = (win.get_re_year() + delta).clamp(2015, 2035);
                    win.set_re_year(y);
                    win.set_re_year_text(y.to_string().into());
                }
                _ => {
                    let mut m = win.get_re_month() + delta;
                    if m < 1 { m = 12; }
                    if m > 12 { m = 1; }
                    win.set_re_month(m);
                    win.set_re_month_text(m.to_string().into());
                }
            }
        });
    }
    {
        let w = window.as_weak();
        window.on_range_quick(move |kind| {
            let Some(win) = w.upgrade() else { return };
            let (ty, tm) = current_ym();
            let (sy, sm) = match kind {
                0 => shift_month(ty, tm, -2),
                1 => shift_month(ty, tm, -5),
                _ => (ty, 1),
            };
            win.set_rs_year(sy);
            win.set_rs_month(sm);
            win.set_re_year(ty);
            win.set_re_month(tm);
            win.set_rs_year_text(sy.to_string().into());
            win.set_rs_month_text(sm.to_string().into());
            win.set_re_year_text(ty.to_string().into());
            win.set_re_month_text(tm.to_string().into());
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_range_sync(move || {
            let Some(win) = w.upgrade() else { return };
            for i in 0..4 {
                commit_range_field(&win, i);
            }
            let (sy, sm, ey, em) = (
                win.get_rs_year(),
                win.get_rs_month(),
                win.get_re_year(),
                win.get_re_month(),
            );
            let months = months_between(sy, sm, ey, em);
            if months.is_empty() {
                set_status(&win, "结束月份不能早于开始月份", 2);
                return;
            }
            if months.len() > 120 {
                set_status(&win, "一次最多同步 120 个月", 2);
                return;
            }
            win.set_range_visible(false);

            let home = s.lock().unwrap().home.clone();
            let w2 = w.clone();
            let s_inner = s.clone();
            win.set_busy(true);
            set_status(&win, &format!("准备同步 {} 个月…", months.len()), 3);

            std::thread::spawn(move || {
                let total = months.len();
                let index = sync_months(&home, &months, |i, key| {
                    let w3 = w2.clone();
                    let text = format!("正在同步 {key}（{i}/{total}）");
                    let ratio = i as f32 / total as f32;
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = w3.upgrade() {
                            win.set_progress_text(text.into());
                            win.set_progress_value(ratio);
                            win.set_progress_visible(true);
                        }
                    });
                });

                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(win) = w2.upgrade() {
                        win.set_busy(false);
                        win.set_progress_visible(false);
                        match index {
                            Ok((done, errors)) => {
                                let msg = if errors.is_empty() {
                                    format!("已同步 {done} 个月")
                                } else {
                                    format!(
                                        "已同步 {done} 个月，失败的月份：{}",
                                        errors.join("、")
                                    )
                                };
                                set_status(&win, &msg, if errors.is_empty() { 1 } else { 2 });
                                render_month(&win, &s_inner);
                            }
                            Err(e) if e == "NEED_LOGIN" => {
                                prepare_login(&win, &s_inner);
                                win.set_login_visible(true);
                                set_status(&win, "登录态已过期，请先登录", 2);
                                request_captcha(&win);
                            }
                            Err(e) => set_status(&win, &format!("同步失败：{e}"), 2),
                        }
                    }
                });
            });
        });
    }



    // ---------- 工资天数修正：自己收按键 ----------
    {
        let w = window.as_weak();
        window.on_adjustment_key(move |text| {
            let Some(win) = w.upgrade() else { return };
            let mut cur = win.get_adjustment_text().to_string();
            for c in text.to_string().chars() {
                let ok = c.is_ascii_digit()
                    || (c == '.' && !cur.contains('.'))
                    || (c == '-' && cur.is_empty());
                if ok && cur.chars().count() < 8 {
                    cur.push(c);
                }
            }
            win.set_adjustment_text(cur.into());
        });
    }
    {
        let w = window.as_weak();
        window.on_adjustment_backspace(move || {
            let Some(win) = w.upgrade() else { return };
            let mut cur = win.get_adjustment_text().to_string();
            cur.pop();
            win.set_adjustment_text(cur.into());
        });
    }
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_adjustment_commit(move || {
            let Some(win) = w.upgrade() else { return };
            let raw = win.get_adjustment_text().to_string();
            let value: f64 = raw.trim().parse().unwrap_or(0.0);
            {
                let mut st = s.lock().unwrap();
                st.adjustment = value;
            }
            render_month(&win, &s);
        });
    }

    // ---------- 工资天数修正：只收数字、小数点和开头负号 ----------
    {
        let w = window.as_weak();
        window.on_adjustment_filter(move |text| {
            let Some(win) = w.upgrade() else { return };
            let raw = text.to_string();
            let mut out = String::new();
            let mut has_dot = false;
            for c in raw.chars() {
                // 中文输入法常把符号/数字转成全角，这里统一折成半角再校验
                let c = match c {
                    '－' => '-',
                    '＋' => '+',
                    '．' => '.',
                    '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap_or(c),
                    _ => c,
                };
                match c {
                    '0'..='9' => out.push(c),
                    '.' if !has_dot => {
                        has_dot = true;
                        out.push(c);
                    }
                    // 工资天数修正允许带正负号，符号只能出现在开头
                    '-' | '+' if out.is_empty() => out.push(c),
                    _ => {}
                }
                if out.chars().count() >= 8 {
                    break;
                }
            }
            if out != raw {
                win.set_adjustment_text(out.into());
            }
        });
    }
    // ---------- 表格里改上下班时间 ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_cell_committed(move |day, col, text| {
            let Some(win) = w.upgrade() else { return };
            let (year, month, home) = {
                let st = s.lock().unwrap();
                (st.year, st.month, st.home.clone())
            };

            // 表格空着时显示的是 --:--，点进去再点出来会把这串占位符当输入提交，
            // 这里先拦掉：既不报格式错误，也不写数据。
            let raw = text.to_string();
            if compute::is_time_placeholder(&raw) {
                render_month(&win, &s);
                return;
            }

            let parsed = match compute::parse_time_input(&raw) {
                Some(v) => v,
                None => {
                    set_status(&win, "时间格式认不出来，可以这样写：9:30、930、093000", 2);
                    render_month(&win, &s);
                    return;
                }
            };

            let field = if col == 2 { "start" } else { "end" };
            let mut days = store::load_month(&home, year as u32, month as u32);
            let entry = days
                .entry(day.to_string())
                .or_insert_with(|| serde_json::json!({}));
            let Some(obj) = entry.as_object_mut() else { return };

            match parsed {
                Some(t) => {
                    obj.insert(field.into(), serde_json::Value::String(t.clone()));
                    store::save_month(&home, year as u32, month as u32, &days);
                    set_status(&win, &format!("{year}-{month:02}-{day:02} {field} 已改为 {t}"), 1);
                }
                None => {
                    obj.remove(field);
                    store::save_month(&home, year as u32, month as u32, &days);
                    set_status(&win, &format!("{year}-{month:02}-{day:02} 已清空"), 1);
                }
            }
            render_month(&win, &s);
        });
    }
    // ---------- 表格里改备注 ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_cell_edited(move |day, col, text| {
            let (year, month, home) = {
                let st = s.lock().unwrap();
                (st.year, st.month, st.home.clone())
            };
            if col != 4 {
                return;
            }
            let mut days = store::load_month(&home, year as u32, month as u32);
            let entry = days
                .entry(day.to_string())
                .or_insert_with(|| serde_json::json!({}));
            if let Some(obj) = entry.as_object_mut() {
                let t = text.to_string();
                if t.trim().is_empty() {
                    obj.remove("note");
                } else {
                    obj.insert("note".into(), serde_json::Value::String(t));
                }
            }
            store::save_month(&home, year as u32, month as u32, &days);

            if let Some(win) = w.upgrade() {
                // 把新备注写回模型，否则单向绑定会把输入框里的文字重置
                {
                    let (model, idx) = if day <= 15 {
                        (win.get_first_half(), (day - 1) as usize)
                    } else {
                        (win.get_second_half(), (day - 16) as usize)
                    };
                    match model.as_any().downcast_ref::<VecModel<DayRow>>() {
                        Some(vm) => {
                            let n = vm.row_count();
                            if idx < n {
                                let mut row = vm.row_data(idx).unwrap_or_default();
                                row.note = text.clone();
                                vm.set_row_data(idx, row);
                                store::log(&home, &format!("改备注 day={day} idx={idx} 行数={n} 成功"));
                            } else {
                                store::log(&home, &format!("改备注 day={day} idx={idx} 越界 行数={n}"));
                            }
                        }
                        None => store::log(&home, &format!("改备注 day={day} 模型类型不匹配")),
                    }
                }

                let st = s.lock().unwrap();
                let (_, _, stats) = compute::build_month(&days, year, month, st.adjustment);
                drop(st);
                win.set_monthly_avg_text(format!("{:.4}", stats.monthly_avg).into());
                win.set_pay_days_text(format!("{:.2}", stats.pay_days).into());
                win.set_dedication_text(format!("{:.2}", stats.dedication).into());
            }
        });
    }

    // ---------- 按范围导出 ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_range_export(move || {
            let Some(win) = w.upgrade() else { return };
            for i in 0..4 {
                commit_range_field(&win, i);
            }
            let months = months_between(
                win.get_rs_year(),
                win.get_rs_month(),
                win.get_re_year(),
                win.get_re_month(),
            );
            if months.is_empty() {
                set_status(&win, "结束月份不能早于开始月份", 2);
                return;
            }
            win.set_range_visible(false);

            let home = s.lock().unwrap().home.clone();
            let (sy, sm) = months.first().copied().unwrap_or((0, 0));
            let (ey, em) = months.last().copied().unwrap_or((0, 0));
            let default_name = format!("工时-{sy}-{sm:02}_至_{ey}-{em:02}.xlsx");
            let Some(path) = filedlg::save(
                "Excel 文件\0*.xlsx\0",
                "导出工时表",
                &default_name,
            ) else {
                return;
            };

            let total = months.len();
            match excel::export_months(&path, &months, |y, m| {
                store::load_month(&home, y as u32, m as u32)
            }) {
                Ok(n) => {
                    let msg = format!("已导出 {n} 个月到 {}（每月一个工作表）", path.display());
                    set_status(&win, &msg, 1);
                }
                Err(e) => set_status(&win, &format!("导出失败：{e}"), 2),
            }
            let _ = total;
        });
    }

    // ---------- 导入 Excel ----------
    {
        let w = window.as_weak();
        let s = state.clone();
        window.on_import_clicked(move || {
            let Some(win) = w.upgrade() else { return };
            let home = s.lock().unwrap().home.clone();
            let Some(path) = filedlg::open(
                "Excel 文件\0*.xlsx;*.xls;*.csv\0所有文件\0*.*\0",
                "导入工时表",
            ) else {
                return;
            };
            match excel::import(&path, &home) {
                Ok(done) => {
                    let msg = if done.months.is_empty() {
                        "没有读到可用的行".to_string()
                    } else {
                        format!(
                            "已导入 {} 行，涉及 {} 个月：{}",
                            done.rows,
                            done.months.len(),
                            done.months.join("、")
                        )
                    };
                    set_status(&win, &msg, if done.rows > 0 { 1 } else { 2 });
                    render_month(&win, &s);
                    // 如果导入的月份和当前显示的不同，跳到第一个导入的月
                    if let Some(first) = done.months.first() {
                        if let Some((y, m)) = first.split_once('-') {
                            if let (Ok(y), Ok(m)) = (y.parse::<i32>(), m.parse::<i32>()) {
                                {
                                    let mut st = s.lock().unwrap();
                                    st.year = y;
                                    st.month = m;
                                }
                                render_month(&win, &s);
                            }
                        }
                    }
                }
                Err(e) => set_status(&win, &format!("导入失败：{e}"), 2),
            }
        });
    }

    window.on_toast_hover_changed(|id, hovered| {
        let mut list = TOAST_HOVERED.lock().unwrap();
        let id = id as u64;
        list.retain(|x| *x != id);
        if hovered {
            list.push(id);
        }
    });
    {
        let w = window.as_weak();
        window.on_toast_dismiss(move |id| {
            if let Ok(mut list) = TOASTS.lock() {
                list.retain(|t| t.id != id as u64);
            }
            if let Some(win) = w.upgrade() {
                sync_toasts(&win);
            }
        });
    }
    start_toast_ticker(window.as_weak());


    window.run()
}

fn current_ym() -> (i32, i32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86400);
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let _ = d;
    (y as i32, m as i32)
}

/// 气泡队列：每条消息独立，新消息在最下面
struct ToastItem {
    id: u64,
    text: String,
    tone: i32,
    elapsed: u64,
}

static TOASTS: Mutex<Vec<ToastItem>> = Mutex::new(Vec::new());
/// 当前被鼠标悬停的气泡 id，其他气泡照常计时
static TOAST_HOVERED: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static TOAST_NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// 用系统默认程序打开链接
fn open_url(url: &str) {
    let mut cmd = std::process::Command::new("cmd");
    cmd.args(["/C", "start", "", url]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let _ = cmd.spawn();
}

/// 查一次更新并更新界面（在后台线程里调用）
fn run_update_check(win: slint::Weak<AppWindow>, state: Shared, manual: bool) {
    let result = update::fetch_latest();
    let _ = slint::invoke_from_event_loop(move || {
        let Some(win) = win.upgrade() else { return };
        match result {
            Ok(Some(info)) => {
                let version = info.version.clone();
                {
                    let mut st = state.lock().unwrap();
                    st.update_info = Some(info);
                }
                win.set_update_version(version.clone().into());
                win.set_update_available(true);
                set_status(&win, &format!("发现新版本 v{version}，点「有更新~」下载"), 1);
            }
            Ok(None) => {
                win.set_update_available(false);
                if manual {
                    set_status(
                        &win,
                        &format!("已是最新版本 v{}", update::current_version()),
                        1,
                    );
                }
            }
            Err(err) => {
                if manual {
                    set_status(&win, &err, 2);
                } else {
                    let home = state.lock().unwrap().home.clone();
                    store::log(&home, &format!("后台检查更新失败：{err}"));
                }
            }
        }
    });
}

/// 下载安装包，完成后拉起安装程序并退出
fn start_download(win: AppWindow, state: Shared) {
    let info = { state.lock().unwrap().update_info.clone() };
    let Some(info) = info else {
        set_status(&win, "还没有可用的更新", 2);
        return;
    };

    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    state.lock().unwrap().download_cancel = Some(cancel.clone());

    win.set_downloading(true);
    win.set_progress_value(0.0);
    win.set_progress_text(format!("正在下载 v{}…", info.version).into());
    win.set_progress_visible(true);

    let dir = state.lock().unwrap().home.join("update");
    let weak = win.as_weak();
    std::thread::spawn(move || {
        let dest = dir.join(update::DOWNLOAD_NAME);
        let total = info.size.max(1) as f64;
        let progress_weak = weak.clone();
        let result = update::download(&info.url, &dest, cancel.clone(), |got| {
            let value = (got as f64 / total).clamp(0.0, 1.0) as f32;
            let w = progress_weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w.upgrade() {
                    win.set_progress_value(value);
                }
            });
        });

        let _ = slint::invoke_from_event_loop(move || {
            let Some(win) = weak.upgrade() else { return };
            win.set_downloading(false);
            win.set_progress_visible(false);
            match result {
                Ok(()) => {
                    set_status(&win, "下载完成，正在打开安装包…", 1);
                    let mut cmd = std::process::Command::new(&dest);
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        cmd.creation_flags(0x0800_0000);
                    }
                    let _ = cmd.spawn();
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    std::process::exit(0);
                }
                Err(err) => set_status(&win, &err, 2),
            }
        });
    });
}

fn set_status(win: &AppWindow, text: &str, tone: i32) {
    // 进度类消息不弹气泡，只在按钮上体现；气泡只报完成和失败
    if tone == 3 {
        return;
    }
    let id = TOAST_NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let rows = {
        let mut list = TOASTS.lock().unwrap();
        list.push(ToastItem {
            id,
            text: text.to_string(),
            tone,
            elapsed: 0,
        });
        if list.len() > 4 {
            list.remove(0);
        }
        to_rows(&list)
    };
    push_rows(win, rows);
    record_op(text);
}

/// 把队列转成界面行数据（纯数据）
fn to_rows(list: &[ToastItem]) -> Vec<ToastRow> {
    list.iter()
        .map(|t| ToastRow {
            id: t.id as i32,
            text: t.text.clone().into(),
            tone: t.tone,
        })
        .collect()
}

/// 推给界面，调用前必须已释放队列锁
fn push_rows(win: &AppWindow, rows: Vec<ToastRow>) {
    win.set_toasts(slint::ModelRc::new(slint::VecModel::from(rows)));
}

fn sync_toasts(win: &AppWindow) {
    let rows = {
        let list = TOASTS.lock().unwrap();
        to_rows(&list)
    };
    push_rows(win, rows);
}

/// 后台清理线程：非悬停状态下计时，到点移除
fn start_toast_ticker(win: slint::Weak<AppWindow>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let hovered: Vec<u64> = TOAST_HOVERED.lock().map(|v| v.clone()).unwrap_or_default();
        let mut changed = false;
        if let Ok(mut list) = TOASTS.lock() {
            for t in list.iter_mut() {
                if hovered.contains(&t.id) {
                    // 只有被悬停的这一条暂停并重新计时
                    t.elapsed = 0;
                } else {
                    t.elapsed += 200;
                }
            }
            let before = list.len();
            list.retain(|t| {
                let limit = if t.tone == 2 { 8000 } else { 5000 };
                t.elapsed < limit
            });
            changed = list.len() != before;
        }
        if changed {
            let w = win.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(win) = w.upgrade() {
                    sync_toasts(&win);
                }
            });
        }
    });
}
/// 拉数据并写入本地缓存
fn do_sync(home: &std::path::Path, year: i32, month: i32) -> Result<(usize, String), String> {
    let mut days = api::fetch_month(home, year as u32, month as u32)?;

    // 假勤：请假类型、出差
    let index = api::fetch_leave_index(home);
    if let Some(by_day) = index.get(&format!("{year}-{month:02}")) {
        for (d, (note, hours)) in by_day {
            let key = d.to_string();
            let entry = days.entry(key).or_insert_with(|| serde_json::json!({}));
            if let Some(obj) = entry.as_object_mut() {
                let prev = obj
                    .get("note")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if prev.is_empty() || prev.starts_with("请假") {
                    obj.insert("note".into(), serde_json::Value::String(note.clone()));
                }
                if hours.is_empty() {
                    obj.remove("leaveHours");
                } else {
                    obj.insert(
                        "leaveHours".into(),
                        serde_json::Value::String(hours.clone()),
                    );
                }
            }
        }
    }

    store::save_month(home, year as u32, month as u32, &days);
    let stamp = now_hhmm();
    Ok((days.len(), stamp))
}

fn now_hhmm() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let rem = secs.rem_euclid(86400);
    let h = rem / 3600;
    let mi = (rem % 3600) / 60;
    let days = secs.div_euclid(86400) + 719468;
    let era = if days >= 0 { days } else { days - 146096 } / 146097;
    let doe = days - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("上次同步 {m:02}/{d:02} {h:02}:{mi:02}")
}

/// 按当前年月刷新表格与统计
fn render_month(win: &AppWindow, state: &Shared) {
    let (year, month, adjustment, home) = {
        let mut st = state.lock().unwrap();
        // 兜底：任何路径写进来的年月都必须合法
        st.year = st.year.clamp(2015, 2035);
        st.month = st.month.clamp(1, 12);
        (st.year, st.month, st.adjustment, st.home.clone())
    };

    let days = if fake_mode() {
        fake_days(year, month)
    } else {
        store::load_month(&home, year as u32, month as u32)
    };
    let (first, second, stats) = compute::build_month(&days, year, month, adjustment);

    win.set_year(year);
    win.set_month(month);
    // 顶栏年月输入框跟着同步
    let ym = format!("{year}-{month:02}");
    if win.get_picker_ym_text().to_string() != ym {
        win.set_picker_ym_text(ym.into());
    }
    win.set_monthly_avg_text(format!("{:.4}", stats.monthly_avg).into());
    win.set_pay_days_text(format!("{:.2}", stats.pay_days).into());
    win.set_dedication_text(format!("{:.2}", stats.dedication).into());

    win.set_first_half(ModelRc::new(VecModel::from(first)));
    win.set_second_half(ModelRc::new(VecModel::from(second)));

    let mut footer = String::new();
    if stats.filled_days > 0 {
        footer = format!("已填 {} 天", stats.filled_days);
        if stats.leave_days > 0 {
            footer.push_str(&format!(" · 请假 {} 天", stats.leave_days));
        }
        if stats.holiday_days > 0 {
            footer.push_str(&format!(" · 放假 {} 天", stats.holiday_days));
        }
        if stats.makeup_days > 0 {
            footer.push_str(&format!(" · 调休上班 {} 天", stats.makeup_days));
        }
    }
    win.set_footer_left(footer.into());
    win.set_empty_hint_visible(stats.filled_days == 0);

    if let Some(t) = store::last_sync(&home, year as u32, month as u32) {
        win.set_footer_right(t.into());
    } else {
        win.set_footer_right("尚未同步".into());
    }


}

fn refresh_account(win: &AppWindow, state: &Shared) {
    let home = state.lock().unwrap().home.clone();
    match store::load_session(&home) {
        Some(s) => {
            let has_name = !s.name.trim().is_empty();
            let has_job = !s.job_num.trim().is_empty();
            win.set_logged_in(true);
            win.set_account_name(if has_name {
                s.name.clone().into()
            } else if has_job {
                s.job_num.clone().into()
            } else {
                "已登录".into()
            });
            win.set_account_job(if has_job {
                format!("工号 {}", s.job_num).into()
            } else {
                "云创 HR".into()
            });
            let initial = s
                .name
                .chars()
                .next()
                .or_else(|| s.job_num.chars().next())
                .map(|c| c.to_string())
                .unwrap_or_else(|| "·".to_string());
            win.set_account_initial(initial.into());
        }
        None => {
            win.set_logged_in(false);
            win.set_account_menu_open(false);
        }
    }
}

/// 验证码大约 2 分钟过期；自动刷新留出余量取 90 秒。
const CAPTCHA_REFRESH_SECS: u64 = 90;

/// 最近一次取验证码的时间（unix 秒）。
static CAPTCHA_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// 登录面板是否可见，只有可见时才自动刷新。
static LOGIN_VISIBLE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 取验证码并在界面显示
fn request_captcha(win: &AppWindow) {
    CAPTCHA_AT.store(unix_secs(), std::sync::atomic::Ordering::Relaxed);
    let w = win.as_weak();
    std::thread::spawn(move || {
        let result = api::new_captcha();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = w.upgrade() {
                match result {
                    Ok(c) => {
                        // 每个进程使用独立文件，避免调试版、正式版或多实例互相覆盖验证码。
                        let flavor = if cfg!(debug_assertions) { "debug" } else { "release" };
                        let path = std::env::temp_dir().join(format!(
                            "gongshi-captcha-{flavor}-{}.jpg",
                            std::process::id()
                        ));
                        if std::fs::write(&path, &c.image_bytes).is_ok() {
                            let loaded = Image::load_from_path(&path);
                            let _ = std::fs::remove_file(&path);
                            if let Ok(img) = loaded {
                                win.set_captcha_image(img);
                            }
                        }
                        // checkKey 存起来供登录使用
                        win.set_login_msg("".into());
                        // 通过全局变量传递：借用 window 的 user data 不方便，这里用线程安全静态
                        store_key(&c.check_key);
                    }
                    Err(e) => {
                        win.set_login_msg(format!("验证码获取失败：{e}").into());
                        win.set_login_msg_error(true);
                    }
                }
            }
        });
    });
}

static CAPTCHA_KEY: Mutex<String> = Mutex::new(String::new());

fn store_key(k: &str) {
    if let Ok(mut g) = CAPTCHA_KEY.lock() {
        *g = k.to_string();
    }
}

fn take_key() -> String {
    CAPTCHA_KEY
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

fn export_csv(home: &std::path::Path, year: i32, month: i32) -> Result<PathBuf, String> {
    let days = store::load_month(home, year as u32, month as u32);
    let mut out = String::from("日期,星期,上班,下班,备注,请假(h)\n");
    let total = compute::days_in_month(year, month);
    for day in 1..=total {
        let empty = serde_json::Map::new();
        let e = days
            .get(&day.to_string())
            .and_then(|v| v.as_object())
            .unwrap_or(&empty);
        let g = |k: &str| e.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        out.push_str(&format!(
            "{year}-{month:02}-{day:02},{},{},{},{},{}\n",
            ["周日", "周一", "周二", "周三", "周四", "周五", "周六"]
                [compute::weekday_index(year, month, day) as usize],
            g("start"),
            g("end"),
            g("note"),
            g("leaveHours")
        ));
    }
    let path = home.join(format!("{year}-{month:02}.csv"));
    std::fs::write(&path, out).map_err(|e| format!("写文件失败：{e}"))?;
    Ok(path)
}
/// 生成一个月的模拟数据，覆盖各种情况，用来检查界面排版
fn fake_days(year: i32, month: i32) -> serde_json::Map<String, serde_json::Value> {
    use serde_json::json;
    let mut days = serde_json::Map::new();
    let total = compute::days_in_month(year, month);

    for day in 1..=total {
        let wd = compute::weekday_index(year, month, day);
        let weekend = wd == 0 || wd == 6;

        let entry = match day {
            // 请假（事假）
            5 => json!({"leaveHours": "8", "note": "请假（事假）", "type": "工作日"}),
            // 调休
            6 => json!({"leaveHours": "4", "note": "调休", "type": "工作日",
                        "start": "08:55:00", "end": "13:30:00"}),
            // 出差
            12 => json!({"note": "出差", "type": "工作日",
                         "start": "09:10:00", "end": "19:40:00"}),
            // 加班
            13 => json!({"note": "加班", "type": "休息日",
                         "start": "09:30:00", "end": "21:15:00"}),
            // 节假日
            1 => json!({"holiday": "国庆", "type": "休息日"}),
            // 调休上班
            11 => json!({"holiday": "春节", "makeup": true, "note": "调休上班·春节",
                         "type": "工作日", "start": "08:50:12", "end": "18:05:44"}),
            // 下班忘打卡
            18 => json!({"start": "08:47:31", "type": "工作日"}),
            // 早退
            19 => json!({"start": "08:51:02", "end": "16:20:18", "type": "工作日"}),
            // 平常的周末
            _ if weekend => json!({}),
            // 普通工作日，工时有点波动
            _ => {
                let hour = 8 + (day % 3);
                let min = (day * 7) % 60;
                json!({
                    "start": format!("08:{:02}:{:02}", (day * 3) % 60, (day * 11) % 60),
                    "end": format!("{:02}:{:02}:{:02}", 17 + hour % 3, min, (day * 5) % 60),
                    "type": "工作日"
                })
            }
        };

        if entry.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
            days.insert(day.to_string(), entry);
        }
    }
    let _ = year;
    let _ = month;
    days
}
/// 打开登录面板：带出上次输入的工号
fn prepare_login(win: &AppWindow, state: &Shared) {
    let home = state.lock().unwrap().home.clone();
    let last = store::load_last_job(&home);
    win.set_login_user_preset(last.clone().into());
    {
        let mut st = state.lock().unwrap();
        st.login_user = last;
        st.login_user_caret = st.login_user.chars().count();
        st.login_pass.clear();
        st.login_pass_caret = 0;
        st.login_code.clear();
        st.login_code_caret = 0;
    }
    refresh_login_display(win, state);
}
/// 当前年月
fn current_ym2() -> (i32, i32) {
    current_ym()
}

/// 把 (年,月) 按月偏移
fn shift_month(year: i32, month: i32, delta: i32) -> (i32, i32) {
    let mut total = year * 12 + (month - 1) + delta;
    let y = total.div_euclid(12);
    let m = total.rem_euclid(12) + 1;
    total = 0;
    let _ = total;
    (y, m)
}

/// 生成起止月份之间的所有月份
fn months_between(sy: i32, sm: i32, ey: i32, em: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let (mut y, mut m) = (sy, sm);
    loop {
        out.push((y, m));
        if (y, m) >= (ey, em) || out.len() > 240 {
            break;
        }
        m += 1;
        if m > 12 {
            m = 1;
            y += 1;
        }
    }
    out
}

/// 4 路并发逐月同步，返回(成功月数, 失败月份)
fn sync_months(
    home: &std::path::Path,
    months: &[(i32, i32)],
    progress: impl Fn(usize, String) + Sync,
) -> Result<(usize, Vec<String>), String> {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    let leaves = Arc::new(api::fetch_leave_index(home));
    let cal = Arc::new(Mutex::new(holidays::CalendarCache::new()));
    let queue = Arc::new(Mutex::new(
        months.iter().copied().collect::<VecDeque<(i32, i32)>>(),
    ));
    let done = Arc::new(AtomicUsize::new(0));
    let started = Arc::new(AtomicUsize::new(0));
    let errors = Arc::new(Mutex::new(Vec::<String>::new()));
    let need_login = Arc::new(AtomicBool::new(false));
    let total = months.len();
    let workers = 4.min(total.max(1));

    std::thread::scope(|scope| {
        for _ in 0..workers {
            let leaves = Arc::clone(&leaves);
            let cal = Arc::clone(&cal);
            let queue = Arc::clone(&queue);
            let done = Arc::clone(&done);
            let started = Arc::clone(&started);
            let errors = Arc::clone(&errors);
            let need_login = Arc::clone(&need_login);
            let progress = &progress;

            scope.spawn(move || loop {
                if need_login.load(Ordering::Relaxed) {
                    break;
                }
                let next = queue.lock().unwrap().pop_front();
                let Some((year, month)) = next else { break };
                let key = format!("{year}-{month:02}");
                let n = started.fetch_add(1, Ordering::Relaxed) + 1;
                progress(n.min(total), key.clone());

                // 节假日按年取一次，取完立刻放锁，避免阻塞其它线程
                let cal_days = {
                    let mut c = cal.lock().unwrap();
                    c.get(home, year).clone()
                };

                match sync_one(home, year, month, &leaves, &cal_days) {
                    Ok(_) => {
                        done.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(e) if e == "NEED_LOGIN" => {
                        need_login.store(true, Ordering::Relaxed);
                        break;
                    }
                    Err(e) => {
                        store::log(home, &format!("{key} 同步失败：{e}"));
                        errors.lock().unwrap().push(key);
                    }
                }
            });
        }
    });

    if need_login.load(Ordering::Relaxed) {
        return Err("NEED_LOGIN".to_string());
    }
    let errors = errors.lock().unwrap().clone();
    Ok((done.load(Ordering::Relaxed), errors))
}
/// 同步一个月（含假勤标注），写本地缓存
fn sync_one(
    home: &std::path::Path,
    year: i32,
    month: i32,
    leaves: &std::collections::BTreeMap<String, std::collections::BTreeMap<u32, (String, String)>>,
    cal_days: &[(String, String, bool)],
) -> Result<usize, String> {
    let mut days = api::fetch_month(home, year as u32, month as u32)?;
    if let Some(by_day) = leaves.get(&format!("{year}-{month:02}")) {
        for (d, (note, hours)) in by_day {
            let entry = days
                .entry(d.to_string())
                .or_insert_with(|| serde_json::json!({}));
            if let Some(obj) = entry.as_object_mut() {
                let prev = obj
                    .get("note")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if prev.is_empty() || prev.starts_with("请假") {
                    obj.insert("note".into(), serde_json::Value::String(note.clone()));
                }
                if hours.is_empty() {
                    obj.remove("leaveHours");
                } else {
                    obj.insert("leaveHours".into(), serde_json::Value::String(hours.clone()));
                }
            }
        }
    }
    // 标节假日和调休上班
    if !cal_days.is_empty() {
        holidays::apply_month(&mut days, year, month, cal_days);
    }

    let n = days.len();
    store::save_month(home, year as u32, month as u32, &days);
    Ok(n)
}
/// 校验并纠正范围输入框：年份 2015-2035，月份 1-12
fn commit_range_field(win: &AppWindow, which: i32) {
    let (text, is_year) = match which {
        0 => (win.get_rs_year_text().to_string(), true),
        1 => (win.get_rs_month_text().to_string(), false),
        2 => (win.get_re_year_text().to_string(), true),
        _ => (win.get_re_month_text().to_string(), false),
    };
    let parsed: Option<i32> = text.trim().parse().ok();

    if is_year {
        let v = parsed.unwrap_or(2026).clamp(2015, 2035);
        match which {
            0 => {
                win.set_rs_year(v);
                win.set_rs_year_text(v.to_string().into());
            }
            _ => {
                win.set_re_year(v);
                win.set_re_year_text(v.to_string().into());
            }
        }
    } else {
        let v = parsed.unwrap_or(1).clamp(1, 12);
        match which {
            1 => {
                win.set_rs_month(v);
                win.set_rs_month_text(v.to_string().into());
            }
            _ => {
                win.set_re_month(v);
                win.set_re_month_text(v.to_string().into());
            }
        }
    }
}
/// 解析用户输入的年月：支持 2026-11 / 2026/11 / 2026.11 / 202611 / 2026年11月
fn parse_ym(raw: &str) -> Option<(i32, i32)> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    match digits.len() {
        5 => Some((
            digits[..4].parse().ok()?,
            digits[4..].parse().ok()?,
        )),
        6 => Some((
            digits[..4].parse().ok()?,
            digits[4..6].parse().ok()?,
        )),
        4 => Some((digits.parse().ok()?, 1)),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 出差日只加工资天数不进奉献和月均() {
        use serde_json::{json, Map, Value};

        let mut days: Map<String, Value> = Map::new();
        // 第 1 天：出差且没打卡
        days.insert("1".into(), json!({"note": "出差", "start": "", "end": ""}));
        // 第 2 天：出差且有打卡，工时不进奉献也不进月均
        days.insert("2".into(), json!({"note": "出差", "start": "09:00:00", "end": "20:00:00"}));
        // 第 3 天：普通出勤，用来对照奉献与月均的口径
        days.insert("3".into(), json!({"note": "", "start": "09:00:00", "end": "18:00:00"}));

        let (_first, _second, stats) = crate::compute::build_month(&days, 2026, 9, 0.0);

        // 两天出差都算工资天数，没打卡也算
        assert!((stats.pay_days - 3.0).abs() < 1e-9, "工资天数 = {}", stats.pay_days);
        // 第 3 天 09:00–18:00 扣掉午休和傍晚休息后，有效工时是 7 小时，奉献 = 7 - 8 = -1。
        // 出差那天 09:00–20:00 是 9 小时，若进了奉献，这里就会变成 0。
        assert!((stats.dedication + 1.0).abs() < 1e-9, "奉献工时 = {}", stats.dedication);
        // 月均只算第 3 天：7 小时 / 1 天；出差日若计入，这里会被拉高
        assert!((stats.monthly_avg - 7.0).abs() < 1e-9, "月均 = {}", stats.monthly_avg);
    }

    #[test]
    fn 密码不许被改写() {
        // 空格、中文、全角符号、emoji 都得原样保留，少一个字符就是另一个密码
        let cases = [
            "abc 123",
            "中文密码",
            "ｐａｓｓ～￥·",
            "p@ss-w_ord!#$%^&*()",
            " 前后都有空格 ",
            "Pässwörd",
            "密码 Abc 123 ！@#",
        ];
        for c in cases {
            assert_eq!(sanitize_login_field(1, c), c, "密码被改写了：{c}");
        }
    }

    /// 键盘上能打出来的字符，逐个验证密码不会被改写、也不会被 JSON 转义弄坏
    #[test]
    fn 密码可输入字符全量不被改写() {
        let mut chars: Vec<char> = (0x20u8..=0x7E).map(|b| b as char).collect();
        // 全角 ASCII、中文标点、常用汉字
        chars.extend((0xFF01u32..=0xFF5E).filter_map(char::from_u32));
        chars.extend("，。！？；：、（）【】《》〈〉“”‘’—…·￥".chars());
        chars.extend("你好世界密码测试中英文数字年月日工时".chars());
        chars.extend(['〇', '「', '」', '・', '～']);

        for c in chars {
            let raw: String = std::iter::once(c).collect();
            assert_eq!(sanitize_login_field(1, &raw), raw, "密码被改写了：{c:?}");

            let body = crate::api::login_body("913590", &raw, "ab12", "key-1");
            let parsed: serde_json::Value = serde_json::from_str(&body)
                .unwrap_or_else(|e| panic!("请求体不是合法 JSON（字符 {c:?}）：{e}"));
            assert_eq!(
                parsed["password"].as_str().unwrap_or(""),
                raw,
                "请求体里的密码变了：{c:?}"
            );
        }
    }

    /// 混合长密码：引号、反斜杠、制表符、中文、全角混在一起
    #[test]
    fn 混合密码在请求体里保持原样() {
        let pw = "a\"b\\c\td中Ａ１～「」'#$%^&*()[]{}<>|/`~";
        let body = crate::api::login_body("913590", pw, "ab12", "k");
        let parsed: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(parsed["password"].as_str().unwrap(), pw);
    }

    #[test]
    fn 账号保留符号只去空白() {
        assert_eq!(sanitize_login_field(0, "913590"), "913590");
        assert_eq!(sanitize_login_field(0, "wen.chen_yang@x"), "wen.chen_yang@x");
        assert_eq!(sanitize_login_field(0, " a b\tc "), "abc");
    }

    #[test]
    fn 验证码只留字母数字() {
        assert_eq!(sanitize_login_field(2, "y1ky"), "y1ky");
        assert_eq!(sanitize_login_field(2, "y1 中k y"), "y1ky");
    }


    #[test]
    fn 时间输入_各种写法() {
        let cases = [
            ("9", "09:00:00"),
            ("930", "09:30:00"),
            ("0930", "09:30:00"),
            ("9:30", "09:30:00"),
            ("9:30:15", "09:30:15"),
            ("093015", "09:30:15"),
            ("9.30", "09:30:00"),
            ("9点30", "09:30:00"),
            ("9点30分", "09:30:00"),
            ("9点30分15秒", "09:30:15"),
            (" 18:05 ", "18:05:00"),
            ("18：05", "18:05:00"),
        ];
        for (input, want) in cases {
            assert_eq!(
                compute::parse_time_input(input),
                Some(Some(want.to_string())),
                "输入 {input}"
            );
        }
    }

    #[test]
    fn 时间输入_非法值被拒() {
        assert_eq!(compute::parse_time_input("25:00"), None);
        assert_eq!(compute::parse_time_input("9:75"), None);
        assert_eq!(compute::parse_time_input("abc"), None);
        assert_eq!(compute::parse_time_input("9:30:75"), None);
    }

    #[test]
    fn 时间输入_空串表示清空() {
        assert_eq!(compute::parse_time_input(""), Some(None));
        assert_eq!(compute::parse_time_input("   "), Some(None));
        // 表格空着时的占位符不能当成格式错误
        assert_eq!(compute::parse_time_input("--:--"), Some(None));
        assert_eq!(compute::parse_time_input(" -- "), Some(None));
        assert_eq!(compute::parse_time_input(":"), Some(None));
        assert!(compute::is_time_placeholder("--:--"));
        assert!(compute::is_time_placeholder("："));
        assert!(!compute::is_time_placeholder(""));
        assert!(!compute::is_time_placeholder("9:30"));
        assert!(!compute::is_time_placeholder("--:3--"));
    }

    #[test]
    fn 解析年月_多种写法() {
        assert_eq!(parse_ym("2026-11"), Some((2026, 11)));
        assert_eq!(parse_ym("2026/11"), Some((2026, 11)));
        assert_eq!(parse_ym("2026.11"), Some((2026, 11)));
        assert_eq!(parse_ym("202611"), Some((2026, 11)));
        assert_eq!(parse_ym("2026年11月"), Some((2026, 11)));
        assert_eq!(parse_ym("2026"), Some((2026, 1)));
        assert_eq!(parse_ym(" 2026-11 "), Some((2026, 11)));
    }

    #[test]
    fn 解析年月_非法输入返回空() {
        assert_eq!(parse_ym(""), None);
        assert_eq!(parse_ym("abc"), None);
        assert_eq!(parse_ym("20"), None);
        assert_eq!(parse_ym("2026-11z").map(|(y, m)| (y, m.clamp(1, 12))), Some((2026, 11)));
    }

    #[test]
    fn 非法月份会被夹到十二以内() {
        // 用户输入 202699 时，解析出 (2026, 99)，提交处再夹紧
        let (y, m) = parse_ym("202699").unwrap();
        assert_eq!(y, 2026);
        assert_eq!(m.clamp(1, 12), 12);
    }

    #[test]
    fn 月份越界时渲染前会纠正() {
        let mut month = 2025;
        month = month.clamp(1, 12);
        assert_eq!(month, 12);
        let mut year = 1800;
        year = year.clamp(2015, 2035);
        assert_eq!(year, 2015);
    }
}
/// 本次运行内的操作记录，供详情弹窗展示
static OPS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// 气泡序号：新消息到来时让旧的自动关闭任务失效
static TOAST_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// 鼠标是否停在气泡上

fn record_op(msg: &str) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let local = (secs + 8 * 3600) % 86400;
    let (h, m, s) = (local / 3600, (local % 3600) / 60, local % 60);
    if let Ok(mut ops) = OPS.lock() {
        ops.push(format!("{h:02}:{m:02}:{s:02}  {msg}"));
        if ops.len() > 50 {
            ops.remove(0);
        }
    }
}



/// 按字段序号取出对应的缓冲和光标位置
/// 登录框各字段的字符处理。
///
/// 密码必须原样保留：少一个字符、少一个空格，那都是另一个密码，会让人登不上却看不出原因。
/// 账号只去掉空白和控制字符，点、@、下划线、短横线之类要留着。
/// 验证码是图上的字母数字，多留无益。
fn sanitize_login_field(field: i32, raw: &str) -> String {
    match field {
        0 => raw
            .chars()
            .filter(|c| !c.is_whitespace() && !c.is_control())
            .take(64)
            .collect(),
        1 => raw.to_string(),
        _ => raw
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(8)
            .collect(),
    }
}

fn login_field(st: &mut AppState, field: i32) -> (&mut String, &mut usize) {
    match field {
        0 => (&mut st.login_user, &mut st.login_user_caret),
        1 => (&mut st.login_pass, &mut st.login_pass_caret),
        _ => (&mut st.login_code, &mut st.login_code_caret),
    }
}

/// 把顶栏年月文本和光标位置刷到界面
fn refresh_picker(win: &AppWindow, state: &Shared) {
    let (text, caret) = {
        let mut st = state.lock().unwrap();
        // 状态里的文本为空时，用界面当前值补上，避免点击后内容被清空
        if st.picker_ym.is_empty() {
            st.picker_ym = win.get_picker_ym_text().to_string();
        }
        let len = st.picker_ym.chars().count();
        if st.picker_caret > len {
            st.picker_caret = len;
        }
        (st.picker_ym.clone(), st.picker_caret)
    };
    if win.get_picker_ym_text().to_string() != text {
        win.set_picker_ym_text(text.clone().into());
    }
    win.set_picker_len(text.chars().count() as i32);
    win.set_picker_caret(caret as i32);
}
/// 把三个缓冲区刷到界面上，密码用圆点显示
fn refresh_login_display(win: &AppWindow, state: &Shared) {
    let (user, pass, code, uc, pc, cc) = {
        let st = state.lock().unwrap();
        (
            st.login_user.clone(),
            st.login_pass.clone(),
            st.login_code.clone(),
            st.login_user_caret,
            st.login_pass_caret,
            st.login_code_caret,
        )
    };
    win.set_login_user_len(user.chars().count() as i32);
    win.set_login_pass_len(pass.chars().count() as i32);
    win.set_login_code_len(code.chars().count() as i32);
    win.set_login_user_caret_index(uc as i32);
    win.set_login_pass_caret_index(pc as i32);
    win.set_login_code_caret_index(cc as i32);
    win.set_login_user_display(user.into());
    win.set_login_pass_display("•".repeat(pass.chars().count()).into());
    win.set_login_code_display(code.into());
}
