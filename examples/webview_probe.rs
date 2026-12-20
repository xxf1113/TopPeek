//! 阶段 0 最小隐藏宿主探针（不参与主程序）：
//! `cargo run --example webview_probe --target x86_64-pc-windows-msvc`
//!
//! 流程：CoInitializeEx(STA) → 隐藏宿主窗口 → CreateCoreWebView2EnvironmentWithOptions
//! → 单一 ICoreWebView2Controller → about:blank → 正常解构退出。
//! 退出码：0 = 全流程成功；1 = 某一步失败或超时（stderr 有原因）。

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    NavigationCompletedEventHandler,
};
use windows::core::PCWSTR;
use windows::Win32::System::WinRT::EventRegistrationToken;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
};

#[derive(Default)]
struct Probe {
    env: Option<ICoreWebView2Environment>,
    controller: Option<ICoreWebView2Controller>,
    navigated: bool,
    failure: Option<String>,
}

fn pump_until(deadline: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while start.elapsed() < deadline {
        unsafe {
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    done()
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn main() {
    let com_ok = unsafe {
        let hr = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
        if !hr.is_ok() {
            eprintln!("CoInitializeEx failed: 0x{:08X}", hr.0 as u32);
        }
        hr.is_ok()
    };

    let exit_code = if com_ok { run() } else { 1 };

    if com_ok {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
    std::process::exit(exit_code);
}

fn run() -> i32 {
    // 隐藏宿主窗口：只需要一个真实 HWND 作为 Controller 的父窗口。
    let hinst =
        unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) };
    let class = wide("TopPeekWebViewProbe");
    let mut wc: windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSEXW =
        unsafe { std::mem::zeroed() };
    wc.cbSize = std::mem::size_of_val(&wc) as u32;
    wc.lpfnWndProc = Some(windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW);
    wc.hInstance = hinst;
    wc.lpszClassName = class.as_ptr();
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::RegisterClassExW(&wc);
    }
    let hwnd = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::CreateWindowExW(
            0,
            class.as_ptr(),
            wide("probe").as_ptr(),
            windows_sys::Win32::UI::WindowsAndMessaging::WS_POPUP,
            0,
            0,
            800,
            600,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null_mut(),
        )
    };
    if hwnd.is_null() {
        eprintln!("CreateWindowExW failed");
        return 1;
    }
    let parent = windows::Win32::Foundation::HWND(hwnd);

    let probe = Rc::new(RefCell::new(Probe::default()));
    let data_dir = std::env::temp_dir().join("toppeek-webview2-probe");
    let user_data = wide(&data_dir.to_string_lossy());

    // 1. 环境（桌面端 Edge 运行时）。
    let p = probe.clone();
    let env_handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
        move |hr, env| -> windows::core::Result<()> {
            let mut probe = p.borrow_mut();
            match (hr.is_ok(), env) {
                (true, Some(env)) => probe.env = Some(env),
                _ => probe.failure = Some(format!("CreateCoreWebView2Environment hr={hr:?}")),
            }
            Ok(())
        },
    ));
    let hr = unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR(std::ptr::null()),
            PCWSTR(user_data.as_ptr()),
            None,
            &env_handler,
        )
    };
    if let Err(err) = hr {
        eprintln!(
            "CreateCoreWebView2EnvironmentWithOptions call failed: {:?}",
            err
        );
        return 1;
    }
    if !pump_until(Duration::from_secs(20), || {
        let p = probe.borrow();
        p.env.is_some() || p.failure.is_some()
    }) {
        eprintln!("timed out waiting for environment");
        return 1;
    }
    let env = {
        let p = probe.borrow();
        if let Some(err) = &p.failure {
            eprintln!("environment failed: {err}");
            return 1;
        }
        p.env.clone().expect("env")
    };

    // 2. 单一 Controller。
    let p = probe.clone();
    let ctrl_handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |hr, ctrl| -> windows::core::Result<()> {
            let mut probe = p.borrow_mut();
            match (hr.is_ok(), ctrl) {
                (true, Some(ctrl)) => probe.controller = Some(ctrl),
                _ => probe.failure = Some(format!("CreateCoreWebView2Controller hr={hr:?}")),
            }
            Ok(())
        },
    ));
    if let Err(err) = unsafe { env.CreateCoreWebView2Controller(parent, &ctrl_handler) } {
        eprintln!("CreateCoreWebView2Controller call failed: {:?}", err);
        return 1;
    }
    if !pump_until(Duration::from_secs(20), || {
        let p = probe.borrow();
        p.controller.is_some() || p.failure.is_some()
    }) {
        eprintln!("timed out waiting for controller");
        return 1;
    }
    let controller = {
        let p = probe.borrow();
        if let Some(err) = &p.failure {
            eprintln!("controller failed: {err}");
            return 1;
        }
        p.controller.clone().expect("controller")
    };

    // 3. 尺寸 + about:blank。
    let webview = match unsafe { controller.CoreWebView2() } {
        Ok(w) => w,
        Err(err) => {
            eprintln!("CoreWebView2 failed: {:?}", err);
            return 1;
        }
    };
    unsafe {
        let _ = controller.SetBounds(windows::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: 800,
            bottom: 600,
        });
        let _ = controller.SetIsVisible(true);
    }
    let p = probe.clone();
    let mut token = EventRegistrationToken::default();
    let nav_handler = NavigationCompletedEventHandler::create(Box::new(
        move |_sender, _args| -> windows::core::Result<()> {
            p.borrow_mut().navigated = true;
            Ok(())
        },
    ));
    if let Err(err) = unsafe { webview.add_NavigationCompleted(&nav_handler, &mut token) } {
        eprintln!("add_NavigationCompleted failed: {:?}", err);
        return 1;
    }
    if let Err(err) = unsafe { webview.Navigate(&windows::core::HSTRING::from("about:blank")) } {
        eprintln!("Navigate failed: {:?}", err);
        return 1;
    }
    let nav_ok = pump_until(Duration::from_secs(15), || probe.borrow().navigated);
    println!("about:blank navigation completed = {nav_ok}");

    // 4. 解构退出。
    unsafe {
        let _ = controller.Close();
    }
    drop(webview);
    drop(controller);
    drop(env);
    drop(probe);
    let _ = pump_until(Duration::from_millis(600), || false);

    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
    }
    println!(
        "probe finished: env+controller created, navigated={nav_ok}, user_data={}",
        data_dir.display()
    );
    if nav_ok {
        0
    } else {
        1
    }
}
