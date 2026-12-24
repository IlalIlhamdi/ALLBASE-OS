use std::collections::HashMap;

use sysinfo::{
    CpuRefreshKind, Disks, MemoryRefreshKind, Pid, ProcessRefreshKind, ProcessesToUpdate,
    RefreshKind, Signal, System,
};

use crate::desktop_map::DesktopNameResolver;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Cpu,
    Memory,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppProcessGroup {
    pub friendly_name: String,
    pub badge_letter: String,
    pub pids: Vec<u32>,
    pub cpu_pct: f32,
    pub memory_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct MonitorSnapshot {
    pub groups: Vec<AppProcessGroup>,
    pub cpu_pct: f32,
    pub ram_pct: f32,
    pub ram_detail: String,
    pub swap_pct: f32,
    pub swap_detail: String,
    pub disk_pct: f32,
    pub disk_detail: String,
}

#[must_use]
pub fn format_memory_size(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GB", b / GIB)
    } else {
        format!("{:.0} MB", (b / MIB).max(1.0))
    }
}

pub struct ProcessSampler {
    system: Option<System>,
    resolver: DesktopNameResolver,
}

impl ProcessSampler {
    #[must_use]
    pub fn new() -> Self {
        let refresh = RefreshKind::nothing()
            .with_memory(MemoryRefreshKind::nothing().with_ram().with_swap())
            .with_cpu(CpuRefreshKind::nothing().with_usage())
            .with_processes(ProcessRefreshKind::nothing().with_cpu().with_memory());

        Self {
            system: System::new_with_specifics(refresh).ok(),
            resolver: DesktopNameResolver::load_from_standard_dirs(),
        }
    }

    pub fn sample(&mut self, sort_col: SortColumn, descending: bool) -> MonitorSnapshot {
        let Some(sys) = self.system.as_mut() else {
            return MonitorSnapshot {
                groups: Vec::new(),
                cpu_pct: 0.0,
                ram_pct: 0.0,
                ram_detail: "0 MB".into(),
                swap_pct: 0.0,
                swap_detail: "0 MB".into(),
                disk_pct: 0.0,
                disk_detail: "Tidak terdeteksi".into(),
            };
        };

        sys.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram().with_swap());
        sys.refresh_cpu_specifics(CpuRefreshKind::nothing().with_usage());
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );

        let mut grouped: HashMap<String, AppProcessGroup> = HashMap::new();
        for (pid, proc_info) in sys.processes() {
            let mem = proc_info.memory();
            if mem == 0 {
                continue;
            }
            let raw_name = proc_info.name().to_string_lossy();
            let friendly = self.resolver.resolve(&raw_name);
            let badge = friendly
                .chars()
                .next()
                .map(|c| c.to_ascii_uppercase().to_string())
                .unwrap_or_else(|| "A".into());

            let entry = grouped
                .entry(friendly.clone())
                .or_insert_with(|| AppProcessGroup {
                    friendly_name: friendly,
                    badge_letter: badge,
                    pids: Vec::new(),
                    cpu_pct: 0.0,
                    memory_bytes: 0,
                });
            entry.pids.push(pid.as_u32());
            entry.cpu_pct += proc_info.cpu_usage();
            entry.memory_bytes = entry.memory_bytes.saturating_add(mem);
        }

        let mut groups: Vec<AppProcessGroup> = grouped.into_values().collect();
        sort_process_groups(&mut groups, sort_col, descending);
        groups.truncate(40);

        let total_ram = sys.total_memory();
        let eff_ram = total_ram.saturating_sub(sys.available_memory());
        let ram_pct = if total_ram > 0 {
            ((eff_ram as f64 / total_ram as f64) * 100.0).clamp(0.0, 100.0) as f32
        } else {
            0.0
        };
        let ram_detail = format!(
            "{} dipakai dari {}",
            format_memory_size(eff_ram),
            format_memory_size(total_ram)
        );

        let total_swap = sys.total_swap();
        let used_swap = sys.used_swap();
        let swap_pct = if total_swap > 0 {
            ((used_swap as f64 / total_swap as f64) * 100.0).clamp(0.0, 100.0) as f32
        } else {
            0.0
        };
        let swap_detail = if total_swap > 0 {
            format!(
                "{} dipakai dari {}",
                format_memory_size(used_swap),
                format_memory_size(total_swap)
            )
        } else {
            "Tidak aktif".into()
        };

        let (disk_pct, disk_detail) = sample_primary_disk();

        MonitorSnapshot {
            groups,
            cpu_pct: sys.global_cpu_usage().clamp(0.0, 100.0),
            ram_pct,
            ram_detail,
            swap_pct,
            swap_detail,
            disk_pct,
            disk_detail,
        }
    }
}

pub fn sort_process_groups(groups: &mut [AppProcessGroup], col: SortColumn, descending: bool) {
    groups.sort_by(|a, b| {
        let ord = match col {
            SortColumn::Name => a
                .friendly_name
                .to_ascii_lowercase()
                .cmp(&b.friendly_name.to_ascii_lowercase()),
            SortColumn::Cpu => a
                .cpu_pct
                .partial_cmp(&b.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal),
            SortColumn::Memory => a.memory_bytes.cmp(&b.memory_bytes),
        };
        if descending { ord.reverse() } else { ord }
    });
}

fn sample_primary_disk() -> (f32, String) {
    let Ok(disks) = Disks::new_with_refreshed_list() else {
        return (0.0, "Penyimpanan tidak terdeteksi".into());
    };
    let Some(primary) = disks.iter().max_by_key(|d| d.total_space()) else {
        return (0.0, "Penyimpanan tidak terdeteksi".into());
    };
    let total = primary.total_space();
    let avail = primary.available_space();
    let used = total.saturating_sub(avail);
    let pct = if total > 0 {
        ((used as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
    } else {
        0.0
    };
    let detail = format!(
        "{} bebas dari {}",
        format_memory_size(avail),
        format_memory_size(total)
    );
    (pct, detail)
}

/// Mengirim sinyal `SIGTERM` (tutup halus) ke seluruh PID dalam grup aplikasi.
pub fn send_signal_to_pids(pids: &[u32], force_kill: bool) {
    let refresh = RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing());
    let Ok(sys) = System::new_with_specifics(refresh) else {
        return;
    };
    let sig = if force_kill {
        Signal::Kill
    } else {
        Signal::Term
    };
    for &raw_pid in pids {
        if let Some(proc_ref) = sys.process(Pid::from_u32(raw_pid)) {
            let _ = proc_ref.kill_with(sig);
        }
    }
}

/// Memeriksa apakah masih ada PID dari grup aplikasi yang tetap hidup (macet setelah SIGTERM).
#[must_use]
pub fn filter_still_running_pids(pids: &[u32]) -> Vec<u32> {
    let refresh = RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing());
    let Ok(sys) = System::new_with_specifics(refresh) else {
        return Vec::new();
    };
    pids.iter()
        .copied()
        .filter(|&raw_pid| sys.process(Pid::from_u32(raw_pid)).is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_memory_sizes_and_sorts_groups_accurately() {
        assert_eq!(format_memory_size(256 * 1024 * 1024), "256 MB");
        assert_eq!(format_memory_size(2 * 1024 * 1024 * 1024), "2.00 GB");

        let mut groups = vec![
            AppProcessGroup {
                friendly_name: "LibreOffice".into(),
                badge_letter: "L".into(),
                pids: vec![10],
                cpu_pct: 4.5,
                memory_bytes: 300 * 1024 * 1024,
            },
            AppProcessGroup {
                friendly_name: "Firefox".into(),
                badge_letter: "F".into(),
                pids: vec![20, 21],
                cpu_pct: 18.2,
                memory_bytes: 720 * 1024 * 1024,
            },
        ];

        sort_process_groups(&mut groups, SortColumn::Memory, true);
        assert_eq!(groups[0].friendly_name, "Firefox");

        sort_process_groups(&mut groups, SortColumn::Name, false);
        assert_eq!(groups[0].friendly_name, "Firefox");
    }
}
