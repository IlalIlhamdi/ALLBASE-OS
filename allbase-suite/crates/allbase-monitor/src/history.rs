use std::collections::VecDeque;

pub const HISTORY_CAPACITY: usize = 60;

/// Buffer cincin 60 sampel (riwayat 60 detik) hemat alokasi untuk grafik performa ringan.
#[derive(Debug, Clone)]
pub struct PerformanceHistory {
    pub cpu: VecDeque<f32>,
    pub ram: VecDeque<f32>,
    pub swap: VecDeque<f32>,
    pub disk: VecDeque<f32>,
}

impl Default for PerformanceHistory {
    fn default() -> Self {
        Self {
            cpu: VecDeque::from(vec![0.0; HISTORY_CAPACITY]),
            ram: VecDeque::from(vec![0.0; HISTORY_CAPACITY]),
            swap: VecDeque::from(vec![0.0; HISTORY_CAPACITY]),
            disk: VecDeque::from(vec![0.0; HISTORY_CAPACITY]),
        }
    }
}

impl PerformanceHistory {
    pub fn push_sample(&mut self, cpu_pct: f32, ram_pct: f32, swap_pct: f32, disk_pct: f32) {
        push_ring(&mut self.cpu, (cpu_pct / 100.0).clamp(0.0, 1.0));
        push_ring(&mut self.ram, (ram_pct / 100.0).clamp(0.0, 1.0));
        push_ring(&mut self.swap, (swap_pct / 100.0).clamp(0.0, 1.0));
        push_ring(&mut self.disk, (disk_pct / 100.0).clamp(0.0, 1.0));
    }
}

fn push_ring(ring: &mut VecDeque<f32>, value: f32) {
    if ring.len() >= HISTORY_CAPACITY {
        ring.pop_front();
    }
    ring.push_back(value);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maintains_exact_60_second_window_bounded_between_0_and_1() {
        let mut hist = PerformanceHistory::default();
        assert_eq!(hist.cpu.len(), 60);

        for i in 0..80 {
            hist.push_sample(i as f32, 45.0, 15.0, 62.0);
        }

        assert_eq!(hist.cpu.len(), 60);
        assert_eq!(hist.ram.len(), 60);
        assert!((hist.cpu[59] - 0.79).abs() < 0.01);
        assert!((hist.ram[59] - 0.45).abs() < 0.01);
    }
}
