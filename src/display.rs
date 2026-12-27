use std::{collections::BTreeMap, mem::size_of, ptr::null_mut};
use windows_sys::Win32::{Devices::Display::*, Foundation::*, Graphics::Gdi::*};

#[derive(Clone, Debug)]
pub struct Screen {
    pub key: String,
    pub name: String,
    pub level: u32,
    pub online: bool,
}
struct Monitor {
    handle: HANDLE,
    min: u32,
    max: u32,
    screen: Screen,
}
impl Drop for Monitor {
    fn drop(&mut self) {
        unsafe {
            DestroyPhysicalMonitor(self.handle);
        }
    }
}
fn name(id: &str) -> String {
    match id {
        "AOC2402" => "AOC 24G2W1G4",
        "GBT2744" => "Gigabyte G27Q2",
        "RTK2555" => "HDMI · RTK2555",
        "DEL41FC" => "Dell S2421NX",
        "" => "Pantalla",
        other => other,
    }
    .to_owned()
}
fn pct(v: u32, lo: u32, hi: u32) -> u32 {
    if hi <= lo {
        return 0;
    }
    (((v.clamp(lo, hi) - lo) as u64 * 100 + (hi - lo) as u64 / 2) / (hi - lo) as u64) as u32
}
fn raw(v: u32, lo: u32, hi: u32) -> u32 {
    lo + ((v.min(100) as u64 * (hi - lo) as u64 + 50) / 100) as u32
}
impl Monitor {
    fn read(&mut self) {
        let mut v = 0;
        self.screen.online =
            unsafe { GetMonitorBrightness(self.handle, &mut self.min, &mut v, &mut self.max) } != 0
                && self.max > self.min;
        if self.screen.online {
            self.screen.level = pct(v, self.min, self.max);
        }
    }
    fn set(&mut self, v: u32) {
        if !self.screen.online {
            self.read()
        }
        if !self.screen.online {
            return;
        }
        let val = raw(v, self.min, self.max);
        self.screen.online = unsafe { SetMonitorBrightness(self.handle, val) } != 0;
        if self.screen.online {
            self.screen.level = v;
        }
    }
}
unsafe extern "system" fn collect(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> i32 {
    let list = &mut *(data as *mut Vec<Monitor>);
    let mut info: MONITORINFOEXW = std::mem::zeroed();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(h, &mut info.monitorInfo) == 0 {
        return 1;
    }
    let mut n = 0;
    if GetNumberOfPhysicalMonitorsFromHMONITOR(h, &mut n) == 0 || n == 0 || n > 64 {
        return 1;
    }
    let mut p: Vec<PHYSICAL_MONITOR> = (0..n).map(|_| std::mem::zeroed()).collect();
    if GetPhysicalMonitorsFromHMONITOR(h, n, p.as_mut_ptr()) == 0 {
        return 1;
    }
    for (j, m) in p.iter().enumerate() {
        let mut dev: DISPLAY_DEVICEW = std::mem::zeroed();
        dev.cb = size_of::<DISPLAY_DEVICEW>() as u32;
        EnumDisplayDevicesW(info.szDevice.as_ptr(), j as u32, &mut dev, 0);
        let id = String::from_utf16_lossy(&dev.DeviceID);
        let model = id.split('\\').nth(1).unwrap_or("");
        let key = format!(
            "{}:{}:{}",
            String::from_utf16_lossy(&info.szDevice).trim_end_matches('\0'),
            j,
            model
        );
        list.push(Monitor {
            handle: m.hPhysicalMonitor,
            min: 0,
            max: 0,
            screen: Screen {
                key,
                name: name(model),
                level: 0,
                online: false,
            },
        });
    }
    1
}
fn scan() -> Vec<Monitor> {
    let mut list: Vec<Monitor> = vec![];
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            std::ptr::null(),
            Some(collect),
            &mut list as *mut _ as isize,
        );
    }
    list.sort_by_key(|m| match m.screen.name.as_bytes().first() {
        Some(b'A') => 0,
        Some(b'G') => 1,
        Some(b'H') => 2,
        _ => 3,
    });
    for m in &mut list {
        m.read()
    }
    list
}
pub fn probe() -> String {
    scan()
        .iter()
        .map(|m| {
            format!(
                "{} | {} | {}% | DDC: {}\n",
                m.screen.key, m.screen.name, m.screen.level, m.screen.online
            )
        })
        .collect()
}
pub enum Job {
    Scan,
    Set(u64, Vec<(String, u32)>),
    Verify(u64),
}
pub fn run(rx: std::sync::mpsc::Receiver<Job>, notify: impl Fn(u64, Vec<Screen>)) {
    let mut list: Vec<Monitor> = Vec::new();
    let mut seq = 0;
    while let Ok(first) = rx.recv() {
        let mut changes = BTreeMap::new();
        let mut refresh = false;
        let mut verify = false;
        for job in std::iter::once(first).chain(rx.try_iter()) {
            match job {
                Job::Scan => refresh = true,
                Job::Set(id, values) => {
                    seq = id;
                    changes.extend(values);
                    verify = false;
                }
                Job::Verify(id) => {
                    verify = id == seq;
                }
            }
        }
        if refresh {
            list = scan()
        }
        for m in &mut list {
            if let Some(v) = changes.get(&m.screen.key) {
                m.set(*v)
            }
            if verify {
                m.read()
            }
        }
        notify(seq, list.iter().map(|m| m.screen.clone()).collect());
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        for v in 0..=100 {
            assert_eq!(pct(raw(v, 10, 210), 10, 210), v)
        }
        assert_eq!(raw(110, 1, 50), 50);
        assert_eq!(pct(4, 4, 4), 0);
    }
}

#[cfg(test)]
#[test]
#[ignore = "Hardware test: sends the current brightness to four monitors"]
fn four_monitors() {
    let (tx, jobs) = std::sync::mpsc::channel();
    let (reply, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || run(jobs, move |seq, s| reply.send((seq, s)).unwrap()));
    tx.send(Job::Scan).unwrap();
    let (_, before) = rx.recv().unwrap();
    assert_eq!(before.len(), 4);
    assert!(before.iter().all(|s| s.online && s.level == 30));
    tx.send(Job::Set(
        1,
        before.iter().map(|s| (s.key.clone(), s.level)).collect(),
    ))
    .unwrap();
    let (seq, after) = rx.recv().unwrap();
    assert_eq!(seq, 1);
    assert!(after.iter().all(|s| s.online));
    std::thread::sleep(std::time::Duration::from_millis(650));
    tx.send(Job::Verify(1)).unwrap();
    let (_, verified) = rx.recv().unwrap();
    assert_eq!(verified.len(), 4);
    for s in verified {
        println!("{s:?}");
        assert!(s.online && s.level == 30);
    }
    drop(tx);
    worker.join().unwrap();
}
