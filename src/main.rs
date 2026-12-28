#![windows_subsystem = "windows"]
mod calendar;
mod display;
use calendar::*;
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

const SCROLL: u32 = WM_APP + 12;
thread_local! {static HOOK:std::cell::Cell<HHOOK>=const{std::cell::Cell::new(null_mut())};static DEST:std::cell::Cell<HWND>=const{std::cell::Cell::new(null_mut())};}
unsafe fn stop_hook() {
    HOOK.with(|slot| {
        let hook = slot.replace(null_mut());
        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
    });
}
unsafe fn hover(h: HWND) {
    HOOK.with(|slot| {
        if slot.get().is_null() {
            let hook =
                SetWindowsHookExW(WH_MOUSE_LL, Some(wheel_hook), GetModuleHandleW(null()), 0);
            if !hook.is_null() {
                slot.set(hook);
                SetTimer(h, 8, 300, None);
            }
        }
    });
}
unsafe fn over_icon(h: HWND, p: POINT) -> bool {
    let mut id: NOTIFYICONIDENTIFIER = zeroed();
    id.cbSize = size_of::<NOTIFYICONIDENTIFIER>() as u32;
    id.hWnd = h;
    id.uID = 1;
    let mut r: RECT = zeroed();
    Shell_NotifyIconGetRect(&id, &mut r) == 0
        && p.x >= r.left
        && p.x < r.right
        && p.y >= r.top
        && p.y < r.bottom
}
unsafe extern "system" fn wheel_hook(code: i32, msg: usize, data: isize) -> isize {
    if code == 0 && msg as u32 == WM_MOUSEWHEEL {
        let e = &*(data as *const MSLLHOOKSTRUCT);
        let h = DEST.with(|d| d.get());
        if !h.is_null()
            && over_icon(h, e.pt)
            && PostMessageW(h, SCROLL, (e.mouseData >> 16) as usize, 0) != 0
        {
            return 1;
        }
    }
    CallNextHookEx(null_mut(), code, msg, data)
}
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
type Levels = std::collections::BTreeMap<String, u32>;
fn snapshot(displays: &[Screen]) -> Levels {
    displays
        .iter()
        .filter(|d| d.online)
        .map(|d| (d.key.clone(), d.level))
        .collect()
}
fn slot(i: usize) -> PathBuf {
    config().with_file_name(format!("preset-{}.txt", i + 1))
}
fn read_slot(i: usize) -> Levels {
    fs::read_to_string(slot(i))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (k, v) = line.rsplit_once(' ')?;
            Some((k.into(), v.parse::<u32>().ok()?.min(100)))
        })
        .collect()
}
struct Fade {
    start: std::time::Instant,
    levels: Levels,
    target: u32,
    seconds: f64,
}
struct App {
    fade: Option<Fade>,
    slots: [Levels; 3],
    saved: Option<usize>,
    wheel: i32,
    section: u8,
    plan: Plan,
    due: Option<(usize, i32, usize)>,
    error: bool,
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
        292 + self.extra() + if self.section == 2 { 202 } else { 0 }
    }
    fn extra(&self) -> i32 {
        if self.section == 1 {
            56 * self.displays.len().max(1) as i32
        } else {
            0
        }
    }
    unsafe fn arm(&mut self, h: HWND) {
        KillTimer(h, 5);
        let (d, m, ms) = clock();
        self.due = self.plan.next(d, m).map(|(delta, i)| {
            SetTimer(h, 5, (delta * 60000 - ms + 150) as u32, None);
            (
                (d + ((m + delta) / 1440) as usize) % 7,
                self.plan.times[i],
                i,
            )
        });
        InvalidateRect(h, null(), 0);
    }
    unsafe fn tick(&mut self, h: HWND) {
        let (day, min, _) = clock();
        if let Some((d, m, i)) = self.due {
            if d == day && min == m {
                self.cancel(h);
                let target = self.plan.levels[i];
                if self.plan.minutes == 0 {
                    self.change(h, 0, target)
                } else {
                    self.fade = Some(Fade {
                        start: std::time::Instant::now(),
                        levels: snapshot(&self.displays),
                        target,
                        seconds: (self.plan.minutes * 60) as f64,
                    });
                    self.advance(h);
                }
            }
        }
        self.arm(h);
    }
    unsafe fn cancel(&mut self, h: HWND) {
        self.fade = None;
        KillTimer(h, 6);
        InvalidateRect(h, null(), 0);
    }
    unsafe fn advance(&mut self, h: HWND) {
        let Some(f) = &self.fade else { return };
        let t = f.start.elapsed().as_secs_f64() / f.seconds;
        let values = f
            .levels
            .iter()
            .map(|(k, a)| (k.clone(), interpolate(*a, f.target, t)))
            .collect();
        if t >= 1. {
            self.cancel(h);
        } else {
            SetTimer(h, 6, (f.seconds * 10.).min(15000.) as u32, None);
        }
        self.apply(h, &values);
    }
    unsafe fn save_slot(&mut self, h: HWND, i: usize) {
        let values = snapshot(&self.displays);
        if values.is_empty() {
            return;
        }
        let text: String = values.iter().map(|(k, v)| format!("{k} {v}\n")).collect();
        let path = slot(i);
        let tmp = path.with_extension("tmp");
        self.error = fs::write(&tmp, text)
            .and_then(|_| fs::rename(tmp, path))
            .is_err();
        if !self.error {
            self.slots[i] = values;
            self.saved = Some(i);
            SetTimer(h, 7, 1600, None);
        }
        InvalidateRect(h, null(), 0);
    }
    unsafe fn edit(&mut self, h: HWND, x: i32, y: i32, wheel: i32) {
        let mut p = self.plan.clone();
        if (0..36).contains(&y) && (16..345).contains(&x) && wheel == 0 {
            let i = ((x - 16) / 47) as usize;
            p.days[i] = !p.days[i];
        } else if (42..130).contains(&y) {
            let i = ((y - 42) / 44) as usize;
            if x < 99 {
                if wheel != 0 {
                    return;
                }
                p.enabled[i] = !p.enabled[i];
            } else if x < 218 {
                let dir = if wheel != 0 {
                    wheel
                } else if x < 132 {
                    -1
                } else if x >= 184 {
                    1
                } else {
                    return;
                };
                p.levels[i] = (p.levels[i] as i32 + dir * 5).clamp(0, 100) as u32;
            } else {
                let dir = if wheel != 0 {
                    wheel
                } else if x < 251 {
                    -1
                } else if x >= 312 {
                    1
                } else {
                    return;
                };
                p.shift(i, dir * 15)
            }
        } else if (138..182).contains(&y) {
            let dir = if wheel != 0 {
                wheel
            } else if (195..233).contains(&x) {
                -1
            } else if x >= 306 {
                1
            } else {
                return;
            };
            let j = DUR.iter().position(|v| *v == p.minutes).unwrap() as i32;
            p.minutes = DUR[(j + dir).clamp(0, DUR.len() as i32 - 1) as usize];
        } else if y < 0 && wheel == 0 {
            p.active = !p.active
        } else {
            return;
        }
        self.error = p.save().is_err();
        if !self.error {
            self.cancel(h);
            self.plan = p;
            self.arm(h);
        }
        InvalidateRect(h, null(), 0);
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
        self.cancel(h);
        let values = self
            .displays
            .iter()
            .enumerate()
            .filter(|(i, _)| row == 0 || row == i + 1)
            .map(|(_, d)| (d.key.clone(), v))
            .collect();
        self.apply(h, &values);
    }
    unsafe fn apply(&mut self, h: HWND, values: &Levels) {
        let mut changes = vec![];
        for d in &mut self.displays {
            if let Some(&v) = values.get(&d.key) {
                if d.online && d.level != v {
                    d.level = v;
                    changes.push((d.key.clone(), v));
                }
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
        let mut old: RECT = zeroed();
        GetWindowRect(h, &mut old);
        let y = if if show {
            p.y < (area.top + area.bottom) / 2
        } else {
            old.top - area.top <= area.bottom - old.bottom
        } {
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
        self.section = 0;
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
        } else if self.section == 1 && y >= 236 && y < 236 + self.displays.len() as i32 * 56 {
            Some(((y - 236) / 56 + 1) as usize)
        } else {
            None
        }
    }
    unsafe fn input(&mut self, h: HWND, msg: u32, lp: isize) {
        let x = ((lp as i16) as f32 / self.scale).round() as i32;
        let y = (((lp >> 16) as i16) as f32 / self.scale).round() as i32;
        if msg == WM_RBUTTONUP {
            if (150..186).contains(&y) {
                for i in 0..3 {
                    if (16 + 112 * i..121 + 112 * i).contains(&x) {
                        self.save_slot(h, i as usize);
                    }
                }
            }
            return;
        }
        if msg == WM_LBUTTONDOWN {
            if y < 58 {
                if x >= 310 {
                    ShowWindow(h, SW_HIDE);
                } else if x >= 254 {
                    self.scan(h)
                }
                return;
            }
            let cy = 236 + self.extra();
            if (196..236).contains(&y) || (cy..cy + 44).contains(&y) {
                if y >= cy && x >= 208 {
                    self.edit(h, x, -1, 0);
                    return;
                }
                let next = if y < 236 { 1 } else { 2 };
                self.section = if self.section == next { 0 } else { next };
                self.place(h, false);
                return;
            }
            if self.section == 2 && y >= 280 {
                self.edit(h, x, y - 280, 0);
                return;
            }
            if (150..186).contains(&y) {
                for i in 0..3 {
                    if (16 + 112 * i..121 + 112 * i).contains(&x) {
                        let k = i as usize;
                        let values = self.slots[k].clone();
                        if values.is_empty() {
                            self.change(h, 0, self.presets[k]);
                        } else {
                            self.cancel(h);
                            self.apply(h, &values);
                        }
                    }
                }
                return;
            }
            if let Some(row) = self.row(y) {
                let cy = if row == 0 {
                    118
                } else {
                    274 + 56 * (row as i32 - 1)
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
                let radius = 8.5 * self.scale;
                let r = radius.ceil() as i32;
                let mix = |a: u32, b: u32, t: f32| {
                    let mut c = 0u32;
                    for shift in [0u32, 8, 16] {
                        let u = ((a >> shift) & 255) as f32;
                        let v = ((b >> shift) & 255) as f32;
                        c |= ((u + (v - u) * t.clamp(0., 1.)).round() as u32) << shift;
                    }
                    c
                };
                for j in -r..=r {
                    for i in -r..=r {
                        let dist = ((i * i + j * j) as f32).sqrt();
                        if dist >= radius + 0.5 {
                            continue;
                        }
                        let base = if j.abs() <= px(3)
                            && px(26 + f) + i >= px(26)
                            && px(26 + f) + i <= px(338)
                        {
                            if i < 0 {
                                GOLD
                            } else {
                                0x44464f
                            }
                        } else if y == 118 {
                            PANEL
                        } else {
                            BG
                        };
                        let c = mix(
                            mix(base, GOLD, radius + 0.5 - dist),
                            0xfff4db,
                            4.6 * self.scale + 0.5 - dist,
                        );
                        SetPixelV(dc, px(26 + f) + i, px(y) + j, rgb(c));
                    }
                }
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
        if self.error {
            text("Error al guardar", 117, 19, 145, 13, GOLD, false, false);
        } else if let Some(i) = self.saved {
            text(
                &format!("P{} guardado", i + 1),
                116,
                19,
                148,
                13,
                GOLD,
                false,
                true,
            );
        } else if self.fade.is_some() {
            text("En transición", 116, 19, 148, 13, GOLD, false, false);
        } else if let Some((d, m, _)) = self.due {
            text(
                &format!("Próx. {} {}", LABELS[d], time(m)),
                116,
                19,
                148,
                13,
                MUTED,
                false,
                false,
            );
        }
        if self.due.is_none() && !self.error && self.saved.is_none() {
            text(
                "Clic dcho. para grabar",
                115,
                19,
                149,
                13,
                MUTED,
                false,
                false,
            );
        }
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
        if self.section == 1 {
            for (i, d) in self.displays.iter().enumerate() {
                let y = 236 + i as i32 * 56;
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
                    246,
                    320,
                    15,
                    MUTED,
                    false,
                    false,
                );
            }
        }
        let y = 150;
        for i in 0..3 {
            let x = 16 + i * 112;
            let k = i as usize;
            let levels = &self.slots[k];
            let v = levels.values().next().copied().unwrap_or(self.presets[k]);
            let label = if levels.values().any(|a| *a != v) {
                "Varios".to_owned()
            } else {
                format!("{v}%")
            };
            let active = count > 0
                && if levels.is_empty() {
                    !mixed && mean == v
                } else {
                    self.displays
                        .iter()
                        .filter(|d| d.online)
                        .all(|d| levels.get(&d.key) == Some(&d.level))
                };
            rect(x, y, 105, 36, 14, if active { 0x473b26 } else { PANEL });
            text(
                &format!("P{}    {}", i + 1, label),
                x + 17,
                y + 7,
                89,
                13,
                if active { GOLD } else { WHITE },
                false,
                true,
            );
        }
        for (id, y, title) in [(1, 196, "Pantallas"), (2, 236 + self.extra(), "Calendario")] {
            rect(20, y, 324, 1, 0, 0x35373f);
            text(title, 24, y + 7, 157, 15, WHITE, false, true);
            let expanded = self.section == id;
            let x = if id == 1 { 321 } else { 148 };
            for k in 0..6 {
                let dy = if expanded { k } else { 5 - k };
                for side in [-1, 1] {
                    rect(x + side * k, y + 17 + dy, 2, 2, 1, MUTED);
                }
            }
            if id == 2 {
                let on = self.plan.active;
                text(
                    if on { "Activo" } else { "Apagado" },
                    185,
                    y + 10,
                    100,
                    13,
                    if on { GOLD } else { MUTED },
                    true,
                    false,
                );
                rect(296, y + 11, 42, 22, 22, if on { GOLD } else { 0x50535e });
                rect(
                    if on { 319 } else { 299 },
                    y + 14,
                    16,
                    16,
                    16,
                    if on { BG } else { WHITE },
                );
            }
        }
        if self.section == 2 {
            for i in 0..7 {
                let x = 16 + i * 47;
                let on = self.plan.days[i as usize];
                rect(x, 281, 41, 33, 12, if on { 0x473b26 } else { PANEL });
                text(
                    DAYS[i as usize],
                    x + 15,
                    286,
                    23,
                    14,
                    if on { GOLD } else { MUTED },
                    false,
                    true,
                );
            }
            let button = |x, y, label: &str| {
                rect(x, y + 3, 30, 31, 12, PANEL);
                text(label, x + 8, y + 4, 22, 19, WHITE, false, false);
            };
            for i in 0..2 {
                let y = 322 + i as i32 * 44;
                let on = self.plan.enabled[i];
                rect(18, y + 10, 17, 17, 6, if on { GOLD } else { 0x454751 });
                if on {
                    text("✓", 20, y + 7, 18, 14, BG, false, true);
                }
                let color = if on { WHITE } else { MUTED };
                text(["Día", "Noche"][i], 43, y + 7, 55, 14, color, false, true);
                for x in [100, 220] {
                    button(x, y, "−");
                    button(x + if x == 100 { 85 } else { 95 }, y, "+");
                }
                text(
                    &format!("{}%", self.plan.levels[i]),
                    133,
                    y + 6,
                    44,
                    15,
                    if on { GOLD } else { MUTED },
                    true,
                    true,
                );
                text(
                    &time(self.plan.times[i]),
                    261,
                    y + 6,
                    53,
                    15,
                    color,
                    false,
                    true,
                );
            }
            rect(20, 411, 324, 1, 0, 0x35373f);
            text("Transición gradual", 20, 429, 171, 15, WHITE, false, true);
            button(197, 424, "−");
            button(315, 424, "+");
            let duration = if self.plan.minutes == 0 {
                "Inmediata".into()
            } else {
                format!("{} min", self.plan.minutes)
            };
            text(&duration, 235, 431, 71, 14, GOLD, false, true);
            text(
                "Empieza a la hora indicada",
                20,
                456,
                320,
                13,
                MUTED,
                false,
                false,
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
                WM_MOUSEMOVE => hover(h),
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
            SCROLL => {
                app.wheel += wp as i16 as i32;
                let n = app.wheel / 120;
                app.wheel %= 120;
                if n != 0 {
                    app.change(h, 0, (app.mean() as i32 + n * 5).clamp(0, 100) as u32);
                }
            }
            WM_PAINT => app.paint(h),
            WM_ACTIVATE if wp & 65535 == 0 => {
                app.drag = None;
                ShowWindow(h, SW_HIDE);
            }
            WM_CAPTURECHANGED => app.drag = None,
            WM_TIMECHANGE => app.arm(h),
            WM_DISPLAYCHANGE | WM_DEVICECHANGE | WM_POWERBROADCAST => {
                if msg == WM_POWERBROADCAST {
                    app.arm(h);
                }
                app.retries = 3;
                SetTimer(h, 3, 2000, None);
            }
            WM_TIMER => {
                KillTimer(h, wp);
                match wp {
                    8 => {
                        let mut p: POINT = zeroed();
                        if GetCursorPos(&mut p) != 0 && over_icon(h, p) {
                            SetTimer(h, 8, 300, None);
                        } else {
                            stop_hook();
                            app.wheel = 0;
                        }
                    }
                    6 => app.advance(h),
                    7 => {
                        app.saved = None;
                        InvalidateRect(h, null(), 0);
                    }
                    5 => app.tick(h),
                    2 => {
                        let _ = app.tx.send(Job::Verify(app.seq));
                    }
                    3 => app.scan(h),
                    4 => app.tray(h, NIM_ADD),
                    _ => {}
                }
            }
            WM_RBUTTONUP | WM_LBUTTONUP | WM_LBUTTONDOWN | WM_MOUSEMOVE => app.input(h, msg, lp),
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
                if msg == WM_MOUSEWHEEL && app.section == 2 && (p.y as f32 / app.scale) >= 196. {
                    app.edit(
                        h,
                        (p.x as f32 / app.scale) as i32,
                        (p.y as f32 / app.scale) as i32 - 280,
                        step / 5,
                    );
                    return true;
                }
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
            fade: None,
            slots: std::array::from_fn(read_slot),
            saved: None,
            wheel: 0,
            section: 0,
            plan: Plan::load(),
            due: None,
            error: false,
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
        app.arm(h);
        APP.with(|s| *s.borrow_mut() = Some(app));
        if args.iter().any(|a| a == "--show") {
            PostMessageW(h, WM_APP, 0, 0);
        }
        DEST.with(|d| d.set(h));
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        stop_hook();
        CloseHandle(mutex);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheel_registration() {
        unsafe {
            hover_test();
        }
    }
    unsafe fn hover_test() {
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(wheel_hook), GetModuleHandleW(null()), 0);
        assert!(!hook.is_null());
        assert_ne!(UnhookWindowsHookEx(hook), 0);
    }
    #[test]
    fn slider_position() {
        assert_eq!(slider(-5), 0);
        assert_eq!(slider(182), 50);
        assert_eq!(slider(360), 100);
    }
}
