use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

use crate::state_machine::{SystemMetrics, compute_ram_percent, compute_swap_percent};

/// Sampler hemat memori yang memakai ulang satu instance `sysinfo::System`
/// tanpa alokasi ulang struktur proses atau disk di setiap siklus polling.
pub struct MetricsSampler {
    system: Option<System>,
    mem_refresh: MemoryRefreshKind,
    cpu_refresh: CpuRefreshKind,
}

impl MetricsSampler {
    #[must_use]
    pub fn new() -> Self {
        let mem_refresh = MemoryRefreshKind::nothing().with_ram().with_swap();
        let cpu_refresh = CpuRefreshKind::nothing().with_usage();
        let initial = RefreshKind::nothing()
            .with_memory(mem_refresh)
            .with_cpu(cpu_refresh);

        Self {
            system: System::new_with_specifics(initial).ok(),
            mem_refresh,
            cpu_refresh,
        }
    }

    /// Membaca RAM efektif `(total - available) / total`, Swap/ZRAM, dan CPU global.
    pub fn sample(&mut self) -> SystemMetrics {
        let Some(sys) = self.system.as_mut() else {
            return SystemMetrics {
                ram_pct: 0.0,
                swap_pct: 0.0,
                cpu_pct: 0.0,
            };
        };

        sys.refresh_memory_specifics(self.mem_refresh);
        sys.refresh_cpu_specifics(self.cpu_refresh);

        let ram_pct = compute_ram_percent(sys.total_memory(), sys.available_memory());
        let swap_pct = compute_swap_percent(sys.total_swap(), sys.used_swap());
        let cpu_pct = f64::from(sys.global_cpu_usage()).clamp(0.0, 100.0);

        SystemMetrics {
            ram_pct,
            swap_pct,
            cpu_pct,
        }
    }
}
