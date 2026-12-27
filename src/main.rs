#![windows_subsystem = "windows"]
mod display;
use display::{Job, Screen};
use std::{
    cell::RefCell,
    fs,
    mem::{size_of, zeroed},
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{channel, Receiver, Sender},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

const TRAY: u32 = WM_APP + 10;
const READY: u32 = WM_APP + 11;
const W: i32 = 364;
const BG: u32 = 0x1b1c22;
const PANEL: u32 = 0x282a31;
const GOLD: u32 = 0xffbe38;
const WHITE: u32 = 0xf5f6fa;
const MUTED: u32 = 0xb3b6c4;
fn rgb(c: u32) -> u32 {
    (c & 255) << 16 | (c & 0xff00) | c >> 16
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn config() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .with_file_name("config.toml")
}
fn presets() -> [u32; 3] {
    let mut v = [10, 30, 80];
    if let Ok(s) = fs::read_to_string(config()) {
        for line in s.lines() {
            if let Some((key, value)) = line.split_once('=') {
                if let Some(idx) = ["noche", "normal", "dia"]
                    .iter()
                    .position(|k| *k == key.trim())
                {
                    if let Ok(n) = value.split('#').next().unwrap_or("").trim().parse::<u32>() {
                        if n <= 100 {
                            v[idx] = n;
                        }
                    }
                }
            }
        }
    }
    v
}
struct App {
    tx: Sender<Job>,
    rx: Receiver<(u64, Vec<Screen>)>,
    seq: u64,
    displays: Vec<Screen>,
    drag: Option<usize>,
    scale: f32,
    presets: [u32; 3],
    icon: HICON,
    taskbar: u32,
    retries: u8,
    loading: bool,
}
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
impl App {
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn height(&self) -> i32 {
        208 + 56 * self.displays.len().max(1) as i32
    }
    fn mean(&self) -> u32 {
        let (sum, n) = self
            .displays
            .iter()
            .filter(|s| s.online)
            .fold((0, 0), |(sum, n), s| (sum + s.level, n + 1));
        (sum + n / 2) / n.max(1)
    }
    unsafe fn tray(&self, h: HWND, op: u32) {
        let mut ni: NOTIFYICONDATAW = zeroed();
        ni.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        ni.hWnd = h;
        ni.uID = 1;
        ni.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        ni.uCallbackMessage = TRAY;
        ni.hIcon = self.icon;
        let count = self.displays.iter().filter(|d| d.online).count();
        let tip = if count == 0 {
            "Luma · Brillo de pantallas".into()
        } else {
            format!("Luma · {} pantallas · {} %", count, self.mean())
        };
        let s = wide(&tip);
        ni.szTip[..s.len()].copy_from_slice(&s);
        if Shell_NotifyIconW(op, &ni) == 0 && op == NIM_ADD {
            SetTimer(h, 4, 3000, None);
        } else if op == NIM_ADD {
            KillTimer(h, 4);
        }
    }
    unsafe fn scan(&mut self, h: HWND) {
        self.loading = true;
        let _ = self.tx.send(Job::Scan);
        InvalidateRect(h, null(), 0);
    }
    unsafe fn change(&mut self, h: HWND, row: usize, v: u32) {
        let mut changes = vec![];
        for (i, d) in self.displays.iter_mut().enumerate() {
            if d.online && (row == 0 || row == i + 1) && d.level != v {
                d.level = v;
                changes.push((d.key.clone(), v));
            }
        }
        if changes.is_empty() {
            return;
        }
        self.seq += 1;
        let _ = self.tx.send(Job::Set(self.seq, changes));
        SetTimer(h, 2, 550, None);
        InvalidateRect(h, null(), 0);
    }
    unsafe fn place(&mut self, h: HWND, show: bool) {
        let mut p: POINT = zeroed();
        GetCursorPos(&mut p);
        let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return;
        }
        let mut dx = 96;
        let mut dy = 96;
        GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        self.scale = dx as f32 / 96.;
        let area = mi.rcWork;
        let (width, height, margin) = (self.px(W), self.px(self.height()), self.px(10));
        let x = area.right - width - margin;
        let y = if p.y < (area.top + area.bottom) / 2 {
            area.top + margin
        } else {
            area.bottom - height - margin
        };
        SetWindowPos(h, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE);
        if show {
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
        }
        InvalidateRect(h, null(), 0);
    }
    unsafe fn open(&mut self, h: HWND) {
        self.presets = presets();
        self.place(h, true);
        self.scan(h);
    }
    unsafe fn receive(&mut self, h: HWND) {
        let mut changed = false;
        while let Ok((id, data)) = self.rx.try_recv() {
            if id == self.seq {
                changed |= data.len() != self.displays.len();
                self.displays = data;
                self.loading = false;
            }
        }
        if changed && IsWindowVisible(h) != 0 {
            self.place(h, false)
        }
        self.tray(h, NIM_MODIFY);
        InvalidateRect(h, null(), 0);
        if self.retries > 0 && (self.displays.len() < 4 || self.displays.iter().any(|d| !d.online))
        {
            self.retries -= 1;
            SetTimer(h, 3, 4000, None);
        }
    }
    unsafe fn menu(&mut self, h: HWND) {
        let m = CreatePopupMenu();
        let mut p: POINT = zeroed();
        GetCursorPos(&mut p);
        AppendMenuW(m, MF_STRING, 1, w!("Abrir Luma"));
        AppendMenuW(m, MF_STRING, 2, w!("Detectar pantallas"));
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        AppendMenuW(m, MF_STRING, 3, w!("Salir"));
        SetForegroundWindow(h);
        let choice = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, null());
        DestroyMenu(m);
        PostMessageW(h, WM_NULL, 0, 0);
        match choice {
            1 => self.open(h),
            2 => self.scan(h),
            3 => {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
            _ => {}
        }
    }
    fn row(&self, y: i32) -> Option<usize> {
        if (68..138).contains(&y) {
            Some(0)
        } else if y >= 148 && y < 148 + self.displays.len() as i32 * 56 {
            Some(((y - 148) / 56 + 1) as usize)
        } else {
            None
        }
    }
    unsafe fn input(&mut self, h: HWND, msg: u32, lp: isize) {
        let x = ((lp as i16) as f32 / self.scale).round() as i32;
        let y = (((lp >> 16) as i16) as f32 / self.scale).round() as i32;
        if msg == WM_LBUTTONDOWN {
            if y < 58 {
                if x >= 310 {
                    ShowWindow(h, SW_HIDE);
                } else if x >= 254 {
                    self.scan(h)
                }
                return;
            }
            if y >= self.height() - 52 {
                for i in 0..3 {
                    if (16 + 112 * i..121 + 112 * i).contains(&x) {
                        self.change(h, 0, self.presets[i as usize]);
                    }
                }
                return;
            }
            if let Some(row) = self.row(y) {
                let cy = if row == 0 {
                    118
                } else {
                    186 + 56 * (row as i32 - 1)
                };
                if (y - cy).abs() <= 15 && (16..=348).contains(&x) {
                    self.drag = Some(row);
                    SetCapture(h);
                }
            }
        }
        if let Some(r) = self.drag {
            self.change(h, r, slider(x));
        }
        if msg == WM_LBUTTONUP {
            self.drag = None;
            ReleaseCapture();
        }
    }
}
fn slider(x: i32) -> u32 {
    (((x - 26).clamp(0, 312) * 100 + 156) / 312) as u32
}

impl App {
    unsafe fn paint(&self, h: HWND) {
        let mut ps: PAINTSTRUCT = zeroed();
        let dst = BeginPaint(h, &mut ps);
        let dc = CreateCompatibleDC(dst);
        let width = self.px(W);
        let height = self.px(self.height());
        let bmp = CreateCompatibleBitmap(dst, width, height);
        let old = SelectObject(dc, bmp);
        SelectObject(dc, GetStockObject(NULL_PEN));
        SetBkMode(dc, TRANSPARENT as i32);
        let px = |n| self.px(n);
        let rect = |x: i32, y: i32, w: i32, z: i32, r: i32, c: u32| {
            let b = CreateSolidBrush(rgb(c));
            let before = SelectObject(dc, b);
            RoundRect(dc, px(x), px(y), px(x + w) + 1, px(y + z) + 1, px(r), px(r));
            SelectObject(dc, before);
            DeleteObject(b);
        };
        let text = |s: &str, x: i32, y: i32, w: i32, size: i32, c: u32, right: bool, bold: bool| {
            let font = CreateFontW(
                -px(size),
                0,
                0,
                0,
                if bold { 600 } else { 400 },
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w!("Segoe UI"),
            );
            let before = SelectObject(dc, font);
            SetTextColor(dc, rgb(c));
            let mut rc = RECT {
                left: px(x),
                top: px(y),
                right: px(x + w),
                bottom: px(y + size + 8),
            };
            let mut u = wide(s);
            DrawTextW(
                dc,
                u.as_mut_ptr(),
                -1,
                &mut rc,
                DT_SINGLELINE
                    | DT_VCENTER
                    | DT_NOPREFIX
                    | DT_END_ELLIPSIS
                    | if right { DT_RIGHT } else { 0 },
            );
            SelectObject(dc, before);
            DeleteObject(font);
        };
        let line = |y: i32, v: u32, on: bool| {
            rect(26, y - 3, 312, 6, 6, 0x44464f);
            if on {
                let f = ((312 * v + 50) / 100) as i32;
                if f > 1 {
                    rect(26, y - 3, f, 6, 6, GOLD)
                }
                rect(26 + f - 8, y - 8, 16, 16, 16, GOLD);
                rect(26 + f - 4, y - 4, 8, 8, 8, 0xfff0cf);
            }
        };
        rect(0, 0, W, self.height(), 0, BG);
        DrawIconEx(
            dc,
            px(18),
            px(18),
            self.icon,
            px(24),
            px(24),
            0,
            null_mut(),
            DI_NORMAL,
        );
        text("Luma", 52, 14, 72, 21, WHITE, false, true);
        let count = self.displays.iter().filter(|d| d.online).count();
        let status = if self.loading {
            "Detectando…".into()
        } else {
            format!("{} de {} activas", count, self.displays.len())
        };
        text(&status, 122, 19, 128, 13, MUTED, false, false);
        text("↻", 272, 14, 32, 21, MUTED, false, false);
        text("×", 321, 12, 24, 24, MUTED, false, false);
        rect(12, 60, W - 24, 80, 20, PANEL);
        text("Todas las pantallas", 25, 70, 227, 17, WHITE, false, true);
        let mean = self.mean();
        let mixed = self.displays.iter().any(|d| d.online && d.level != mean);
        let label = if count == 0 {
            "—".into()
        } else if mixed {
            format!("≈ {} %", mean)
        } else {
            format!("{} %", mean)
        };
        text(&label, 243, 68, 95, 20, GOLD, true, true);
        line(118, mean, count > 0);
        for (i, d) in self.displays.iter().enumerate() {
            let y = 148 + i as i32 * 56;
            text(
                &d.name,
                26,
                y,
                222,
                15,
                if d.online { WHITE } else { MUTED },
                false,
                true,
            );
            let s = if d.online {
                format!("{} %", d.level)
            } else {
                "Sin señal".into()
            };
            text(&s, 240, y, 98, 15, MUTED, true, false);
            line(y + 38, d.level, d.online);
        }
        if self.displays.is_empty() {
            text(
                "Buscando pantallas con DDC/CI…",
                24,
                160,
                320,
                15,
                MUTED,
                false,
                false,
            );
        }
        let y = self.height() - 52;
        for i in 0..3 {
            let x = 16 + i * 112;
            let v = self.presets[i as usize];
            let active = count > 0 && !mixed && mean == v;
            rect(x, y, 105, 36, 14, if active { 0x473b26 } else { PANEL });
            text(
                &format!("{}  {}%", ["Noche", "Normal", "Día"][i as usize], v),
                x + 11,
                y + 7,
                89,
                13,
                if active { GOLD } else { WHITE },
                false,
                true,
            );
        }
        BitBlt(dst, 0, 0, width, height, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        EndPaint(h, &ps);
    }
}
unsafe extern "system" fn wnd(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    if msg == WM_ERASEBKGND {
        return 1;
    }
    if msg == WM_CLOSE {
        APP.with(|s| {
            if let Ok(a) = s.try_borrow() {
                if let Some(app) = a.as_ref() {
                    app.tray(h, NIM_DELETE)
                }
            }
        });
        DestroyWindow(h);
        return 0;
    }
    let handled = APP.with(|s| {
        let Ok(mut state) = s.try_borrow_mut() else {
            return false;
        };
        let Some(app) = state.as_mut() else {
            return false;
        };
        match msg {
            TRAY => match lp as u32 {
                WM_LBUTTONUP => {
                    if IsWindowVisible(h) != 0 {
                        ShowWindow(h, SW_HIDE);
                    } else {
                        app.open(h)
                    }
                }
                WM_RBUTTONUP => app.menu(h),
                _ => {}
            },
            READY => app.receive(h),
            WM_PAINT => app.paint(h),
            WM_ACTIVATE if wp & 65535 == 0 => {
                app.drag = None;
                ShowWindow(h, SW_HIDE);
            }
            WM_CAPTURECHANGED => app.drag = None,
            WM_DISPLAYCHANGE | WM_DEVICECHANGE | WM_POWERBROADCAST => {
                app.retries = 3;
                SetTimer(h, 3, 2000, None);
            }
            WM_TIMER => {
                KillTimer(h, wp);
                match wp {
                    2 => {
                        let _ = app.tx.send(Job::Verify(app.seq));
                    }
                    3 => app.scan(h),
                    4 => app.tray(h, NIM_ADD),
                    _ => {}
                }
            }
            WM_LBUTTONUP | WM_LBUTTONDOWN | WM_MOUSEMOVE => app.input(h, msg, lp),
            WM_MOUSEWHEEL | WM_KEYDOWN => {
                if msg == WM_KEYDOWN && wp == VK_ESCAPE as usize {
                    ShowWindow(h, SW_HIDE);
                    return true;
                }
                let step = if msg == WM_MOUSEWHEEL {
                    if (wp >> 16) as i16 > 0 {
                        5
                    } else {
                        -5
                    }
                } else {
                    match wp as u16 {
                        VK_UP | VK_RIGHT => 5,
                        VK_DOWN | VK_LEFT => -5,
                        _ => return false,
                    }
                };
                let mut p: POINT = zeroed();
                GetCursorPos(&mut p);
                ScreenToClient(h, &mut p);
                let row = if msg == WM_MOUSEWHEEL {
                    app.row((p.y as f32 / app.scale) as i32).unwrap_or(0)
                } else {
                    0
                };
                let base = if row == 0 {
                    app.mean()
                } else {
                    app.displays[row - 1].level
                };
                app.change(h, row, (base as i32 + step).clamp(0, 100) as u32);
            }
            WM_APP => app.open(h),
            _ if msg == app.taskbar => app.tray(h, NIM_ADD),
            _ => return false,
        }
        true
    });
    if handled {
        if msg == WM_POWERBROADCAST {
            1
        } else {
            0
        }
    } else {
        DefWindowProcW(h, msg, wp, lp)
    }
}
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--probe") {
        if let Some(file) = args.get(1) {
            let _ = fs::write(file, display::probe());
        }
        return;
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let cls = w!("Luma.Portable.1");
        let mutex = CreateMutexW(null(), 0, w!("Local\\Luma.Tray.1"));
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(cls, null());
            if !h.is_null() && !args.iter().any(|s| s == "--tray") {
                PostMessageW(h, WM_APP, 0, 0);
            }
            return;
        }
        let instance = GetModuleHandleW(null());
        let icon = LoadIconW(instance, 1usize as _);
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = instance;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = icon;
        wc.lpszClassName = cls;
        wc.lpfnWndProc = Some(wnd);
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            cls,
            w!("Luma"),
            WS_POPUP,
            0,
            0,
            W,
            432,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }
        let round: i32 = 2;
        DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &round as *const _ as _,
            4,
        );
        let (tx, jobs) = channel();
        let (reply, rx) = channel();
        let win = h as usize;
        std::thread::spawn(move || {
            display::run(jobs, move |seq, values| {
                if reply.send((seq, values)).is_ok() {
                    PostMessageW(win as HWND, READY, 0, 0);
                }
            })
        });
        let mut app = App {
            tx,
            rx,
            seq: 0,
            displays: vec![],
            drag: None,
            scale: 1.,
            icon,
            presets: presets(),
            taskbar: RegisterWindowMessageW(w!("TaskbarCreated")),
            retries: 4,
            loading: true,
        };
        app.tray(h, NIM_ADD);
        app.scan(h);
        APP.with(|s| *s.borrow_mut() = Some(app));
        if args.iter().any(|a| a == "--show") {
            PostMessageW(h, WM_APP, 0, 0);
        }
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        CloseHandle(mutex);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slider_position() {
        assert_eq!(slider(-5), 0);
        assert_eq!(slider(182), 50);
        assert_eq!(slider(360), 100);
    }
}
