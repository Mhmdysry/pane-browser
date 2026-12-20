//! Per-process metrics on Linux. WebKit may share a process between views, so we
//! deliberately avoid assigning a whole process's memory to an individual tab.
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::time::Instant;

#[derive(Debug)]
pub struct Task {
    pub pid: u32,
    pub name: String,
    pub rss_kib: u64,
    pub cpu: Option<f64>,
}

#[derive(Default)]
pub struct Sampler {
    previous: HashMap<u32, (u64, u64)>,
    last: Option<Instant>,
    ticks: Option<f64>,
}

fn parse_stat(stat: &str) -> Option<(u32, u64, u64)> {
    let (_, fields) = stat.rsplit_once(')')?;
    let fields: Vec<_> = fields.split_whitespace().collect();
    // After the command name, field 3 is state, 4 parent, 14+15 CPU and 22 start.
    let parent = fields.get(1)?.parse().ok()?;
    let user: u64 = fields.get(11)?.parse().ok()?;
    let system: u64 = fields.get(12)?.parse().ok()?;
    Some((
        parent,
        user.saturating_add(system),
        fields.get(19)?.parse().ok()?,
    ))
}

impl Sampler {
    pub fn sample(&mut self) -> Vec<Task> {
        let root = std::process::id();
        let ticks = *self.ticks.get_or_insert_with(|| {
            std::process::Command::new("getconf")
                .arg("CLK_TCK")
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .and_then(|s| s.trim().parse::<f64>().ok())
                .filter(|t| *t > 0.0)
                .unwrap_or(100.0)
        });
        let at = Instant::now();
        let elapsed = self
            .last
            .replace(at)
            .map(|t| t.elapsed().as_secs_f64().max(0.001));
        let mut all = BTreeMap::new();
        if let Ok(entries) = fs::read_dir("/proc") {
            for entry in entries.flatten() {
                let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                    continue;
                };
                if let Some(data) = fs::read_to_string(entry.path().join("stat"))
                    .ok()
                    .and_then(|s| parse_stat(&s))
                {
                    all.insert(pid, data);
                }
            }
        }
        let mut family = vec![root];
        let mut i = 0;
        while i < family.len() {
            let parent = family[i];
            family.extend(
                all.iter()
                    .filter(|(_, v)| v.0 == parent)
                    .map(|(pid, _)| *pid),
            );
            i += 1;
        }
        let previous = std::mem::take(&mut self.previous);
        family
            .into_iter()
            .filter_map(|pid| {
                let (_, sum, start) = *all.get(&pid)?;
                let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
                let rss_kib = status
                    .lines()
                    .find_map(|l| {
                        l.strip_prefix("VmRSS:")?
                            .split_whitespace()
                            .next()?
                            .parse()
                            .ok()
                    })
                    .unwrap_or(0);
                let name = fs::read_link(format!("/proc/{pid}/exe"))
                    .ok()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .unwrap_or_else(|| "WebKit helper".into());
                let cpu = previous
                    .get(&pid)
                    .filter(|(_, s)| *s == start)
                    .and_then(|(old, _)| {
                        elapsed.map(|dt| 100.0 * sum.saturating_sub(*old) as f64 / (ticks * dt))
                    });
                self.previous.insert(pid, (sum, start));
                Some(Task {
                    pid,
                    name,
                    rss_kib,
                    cpu,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proc_stat_handles_spaces_and_parentheses() {
        assert_eq!(
            parse_stat(
                "47 (odd) process) S 1 5 6 7 8 9 10 11 12 13 140 15 16 17 18 19 20 21 221 23"
            ),
            Some((1, 155, 221))
        );
        assert_eq!(parse_stat("missing"), None);
    }
    #[test]
    fn samples_current_browser() {
        let mut monitor = Sampler::default();
        let first = monitor.sample();
        assert_eq!(first[0].pid, std::process::id());
        assert!(first[0].cpu.is_none());
        assert!(monitor.sample()[0].cpu.is_some());
    }
}
