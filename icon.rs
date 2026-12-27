use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    let dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let mut ico = vec![0u8, 0, 1, 0, 3, 0];
    let mut images = Vec::new();
    for n in [16i32, 32, 64] {
        let mut img = Vec::new();
        for x in [40, n, 2 * n, 2097153, 0, 4 * n * n, 0, 0, 0, 0] {
            img.extend(x.to_le_bytes());
        }
        for y in (0..n).rev() {
            for x in 0..n {
                let mut a = 0;
                for i in 0..4 {
                    for j in 0..4 {
                        let u = ((x * 4 + i) as f32 + 0.5) / (4 * n) as f32 - 0.5;
                        let v = ((y * 4 + j) as f32 + 0.5) / (4 * n) as f32 - 0.5;
                        let d = u.hypot(v);
                        if d < 0.24
                            || (0..8).any(|s| {
                                let t = s as f32 * std::f32::consts::FRAC_PI_4;
                                let p = u * t.cos() + v * t.sin();
                                let q = u * t.sin() - v * t.cos();
                                (p - p.clamp(0.35, 0.44)).hypot(q) < 0.043
                            })
                        {
                            a += 1
                        }
                    }
                }
                img.extend([56, 190, 255, (255 * a / 16) as u8]);
            }
        }
        img.resize(img.len() + ((n + 31) / 32 * 4 * n) as usize, 0);
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((img.len() as u32).to_le_bytes());
        ico.extend((54 + images.len() as u32).to_le_bytes());
        images.extend(img);
    }
    ico.extend(images);
    fs::write(dir.join("luma.ico"), ico).unwrap();
    fs::write(dir.join("app.rc"), "1 ICON \"luma.ico\"\n").unwrap();
    assert!(Command::new("x86_64-w64-mingw32-windres.exe")
        .current_dir(&dir)
        .args(["app.rc", "-O", "coff", "-o", "icon.o"])
        .status()
        .unwrap()
        .success());
}
