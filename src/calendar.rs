use super::*;
#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(t: *mut SYSTEMTIME);
}
pub fn clock() -> (usize, i32, i32) {
    unsafe {
        let mut t: SYSTEMTIME = zeroed();
        GetLocalTime(&mut t);
        (
            (t.wDayOfWeek as usize + 6) % 7,
            t.wHour as i32 * 60 + t.wMinute as i32,
            t.wSecond as i32 * 1000 + t.wMilliseconds as i32,
        )
    }
}
pub const DAYS: [&str; 7] = ["L", "M", "X", "J", "V", "S", "D"];
pub const LABELS: [&str; 7] = ["Lun", "Mar", "Mié", "Jue", "Vie", "Sáb", "Dom"];
pub fn time(m: i32) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub active: bool,
    pub days: [bool; 7],
    pub times: [i32; 3],
    pub enabled: [bool; 3],
}
impl Default for Plan {
    fn default() -> Self {
        Self {
            active: false,
            days: [true; 7],
            times: [480, 1080, 1320],
            enabled: [true; 3],
        }
    }
}
impl Plan {
    pub fn load() -> Self {
        fs::read_to_string(config().with_file_name("horario.txt"))
            .ok()
            .and_then(|s| Self::parse(&s))
            .unwrap_or_default()
    }
    fn parse(s: &str) -> Option<Self> {
        let mut i = s.split_whitespace();
        let mut p = Self::default();
        p.active = i.next()?.parse().ok()?;
        for v in &mut p.days {
            *v = i.next()?.parse().ok()?;
        }
        for j in 0..3 {
            p.enabled[j] = i.next()?.parse().ok()?;
            p.times[j] = i.next()?.parse().ok()?;
            if !(0..1440).contains(&p.times[j]) || p.times[..j].contains(&p.times[j]) {
                return None;
            }
        }
        Some(p)
    }
    fn encode(&self) -> String {
        let mut s = format!("{}\n", self.active);
        for d in self.days {
            s.push_str(&format!("{d} "));
        }
        for i in 0..3 {
            s.push_str(&format!("\n{} {}", self.enabled[i], self.times[i]));
        }
        s
    }
    pub fn save(&self) -> std::io::Result<()> {
        let path = config().with_file_name("horario.txt");
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, self.encode())?;
        fs::rename(tmp, path)
    }
    pub fn shift(&mut self, i: usize, step: i32) {
        let mut m = self.times[i];
        loop {
            m = (m + step).rem_euclid(1440);
            if !self.times.contains(&m) {
                self.times[i] = m;
                break;
            }
        }
    }
    pub fn next(&self, day: usize, minute: i32) -> Option<(i32, usize)> {
        if !self.active {
            return None;
        }
        (0..=7)
            .filter(|n| self.days[(day + *n) % 7])
            .flat_map(|n| {
                (0..3)
                    .filter(|i| self.enabled[*i])
                    .map(move |i| (n as i32 * 1440 + self.times[i] - minute, i))
            })
            .filter(|x| x.0 > 0)
            .min()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn week() {
        let mut p = Plan::default();
        assert_eq!(p.next(0, 0), None);
        p.active = true;
        assert_eq!(p.next(0, 480), Some((600, 1)));
        p.days = [false; 7];
        assert_eq!(p.next(3, 0), None);
        p.days[0] = true;
        assert_eq!(p.next(6, 1439), Some((481, 0)));
        assert_eq!(p.next(0, 1320), Some((9240, 0)));
        assert_eq!(Plan::parse(&p.encode()), Some(p));
    }
    #[test]
    fn midnight() {
        let mut p = Plan::default();
        p.times = [0, 15, 120];
        p.shift(0, 15);
        assert_eq!(p.times[0], 30);
        p.shift(1, -15);
        p.shift(1, -15);
        assert_eq!(p.times[1], 1425);
    }
}
