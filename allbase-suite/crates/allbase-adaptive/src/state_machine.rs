use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AdaptiveMode {
    Aesthetic,
    Performance,
}

impl AdaptiveMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Aesthetic => "aesthetic",
            Self::Performance => "performance",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverrideMode {
    #[default]
    Auto,
    ForceAesthetic,
    ForcePerformance,
}

impl OverrideMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ForceAesthetic => "force_aesthetic",
            Self::ForcePerformance => "force_performance",
        }
    }

    pub fn parse_label(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "otomatis" => Some(Self::Auto),
            "aesthetic" | "force_aesthetic" | "forceaesthetic" | "estetik" => {
                Some(Self::ForceAesthetic)
            }
            "performance" | "force_performance" | "forceperformance" | "performa" => {
                Some(Self::ForcePerformance)
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemMetrics {
    pub ram_pct: f64,
    pub swap_pct: f64,
    pub cpu_pct: f64,
}

/// Menghitung persentase RAM efektif dari `(total - available) / total`
/// agar buffer/cache kernel Linux tidak salah terbaca sebagai RAM penuh.
#[must_use]
pub fn compute_ram_percent(total_bytes: u64, available_bytes: u64) -> f64 {
    if total_bytes == 0 {
        return 0.0;
    }
    let effective_used = total_bytes.saturating_sub(available_bytes);
    ((effective_used as f64) / (total_bytes as f64) * 100.0).clamp(0.0, 100.0)
}

/// Menghitung persentase tekanan Swap/ZRAM dari `swap_used / swap_total`.
#[must_use]
pub fn compute_swap_percent(swap_total_bytes: u64, swap_used_bytes: u64) -> f64 {
    if swap_total_bytes == 0 {
        return 0.0;
    }
    ((swap_used_bytes as f64) / (swap_total_bytes as f64) * 100.0).clamp(0.0, 100.0)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HysteresisConfig {
    pub high_ram_pct: f64,
    pub high_swap_pct: f64,
    pub low_ram_pct: f64,
    pub low_swap_pct: f64,
    pub escalate_cycles: u8,
    pub recover_cycles: u8,
    pub cooldown: Duration,
}

impl Default for HysteresisConfig {
    fn default() -> Self {
        Self {
            high_ram_pct: 75.0,
            high_swap_pct: 60.0,
            low_ram_pct: 60.0,
            low_swap_pct: 40.0,
            escalate_cycles: 2,
            recover_cycles: 3,
            cooldown: Duration::from_secs(15),
        }
    }
}

/// State machine hysteresis & cooldown murni (tanpa I/O) untuk mencegah layar berkedip.
#[derive(Debug, Clone)]
pub struct AdaptiveStateMachine {
    current_mode: AdaptiveMode,
    override_mode: OverrideMode,
    high_streak: u8,
    low_streak: u8,
    last_transition: Option<Instant>,
    config: HysteresisConfig,
}

impl AdaptiveStateMachine {
    #[must_use]
    pub const fn new(initial_mode: AdaptiveMode, config: HysteresisConfig) -> Self {
        Self {
            current_mode: initial_mode,
            override_mode: OverrideMode::Auto,
            high_streak: 0,
            low_streak: 0,
            last_transition: None,
            config,
        }
    }

    #[must_use]
    pub const fn current_mode(&self) -> AdaptiveMode {
        self.current_mode
    }

    #[must_use]
    pub const fn override_mode(&self) -> OverrideMode {
        self.override_mode
    }

    #[must_use]
    pub fn in_cooldown(&self, now: Instant) -> bool {
        self.last_transition
            .is_some_and(|last| now.saturating_duration_since(last) < self.config.cooldown)
    }

    /// Mengatur ulang cooldown (mis. saat mode manual dikembalikan atau pengujian deterministik).
    pub fn reset_cooldown(&mut self) {
        self.last_transition = None;
    }

    /// Menerapkan override manual pengguna (`Auto`, `ForceAesthetic`, `ForcePerformance`).
    /// Override paksa langsung mengubah mode tanpa menunggu siklus hysteresis atau cooldown.
    pub fn set_override(&mut self, mode: OverrideMode, now: Instant) -> Option<AdaptiveMode> {
        self.override_mode = mode;
        self.high_streak = 0;
        self.low_streak = 0;

        match mode {
            OverrideMode::ForceAesthetic => {
                if self.current_mode != AdaptiveMode::Aesthetic {
                    self.current_mode = AdaptiveMode::Aesthetic;
                    self.last_transition = Some(now);
                    return Some(AdaptiveMode::Aesthetic);
                }
                None
            }
            OverrideMode::ForcePerformance => {
                if self.current_mode != AdaptiveMode::Performance {
                    self.current_mode = AdaptiveMode::Performance;
                    self.last_transition = Some(now);
                    return Some(AdaptiveMode::Performance);
                }
                None
            }
            OverrideMode::Auto => {
                self.reset_cooldown();
                None
            }
        }
    }

    /// Mengevaluasi satu sampel metrik sistem. Mengembalikan `Some(new_mode)` hanya saat terjadi transisi.
    pub fn evaluate(&mut self, metrics: SystemMetrics, now: Instant) -> Option<AdaptiveMode> {
        match self.override_mode {
            OverrideMode::ForceAesthetic => {
                self.high_streak = 0;
                self.low_streak = 0;
                if self.current_mode != AdaptiveMode::Aesthetic {
                    self.current_mode = AdaptiveMode::Aesthetic;
                    self.last_transition = Some(now);
                    return Some(AdaptiveMode::Aesthetic);
                }
                return None;
            }
            OverrideMode::ForcePerformance => {
                self.high_streak = 0;
                self.low_streak = 0;
                if self.current_mode != AdaptiveMode::Performance {
                    self.current_mode = AdaptiveMode::Performance;
                    self.last_transition = Some(now);
                    return Some(AdaptiveMode::Performance);
                }
                return None;
            }
            OverrideMode::Auto => {}
        }

        let cooling = self.in_cooldown(now);

        match self.current_mode {
            AdaptiveMode::Aesthetic => {
                let high_pressure = metrics.ram_pct >= self.config.high_ram_pct
                    || metrics.swap_pct >= self.config.high_swap_pct;
                if high_pressure {
                    self.high_streak = self.high_streak.saturating_add(1);
                    self.low_streak = 0;
                } else {
                    self.high_streak = 0;
                }

                if self.high_streak >= self.config.escalate_cycles && !cooling {
                    self.current_mode = AdaptiveMode::Performance;
                    self.high_streak = 0;
                    self.low_streak = 0;
                    self.last_transition = Some(now);
                    return Some(AdaptiveMode::Performance);
                }
            }
            AdaptiveMode::Performance => {
                let low_pressure = metrics.ram_pct <= self.config.low_ram_pct
                    && metrics.swap_pct <= self.config.low_swap_pct;
                if low_pressure {
                    self.low_streak = self.low_streak.saturating_add(1);
                    self.high_streak = 0;
                } else {
                    self.low_streak = 0;
                }

                if self.low_streak >= self.config.recover_cycles && !cooling {
                    self.current_mode = AdaptiveMode::Aesthetic;
                    self.high_streak = 0;
                    self.low_streak = 0;
                    self.last_transition = Some(now);
                    return Some(AdaptiveMode::Aesthetic);
                }
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(ram: f64, swap: f64) -> SystemMetrics {
        SystemMetrics {
            ram_pct: ram,
            swap_pct: swap,
            cpu_pct: 15.0,
        }
    }

    #[test]
    fn computes_ram_from_total_minus_available_and_swap_safely() {
        // 4096 MB total, 2048 MB available (meski cache besar) -> 50.0%
        let pct = compute_ram_percent(4096, 2048);
        assert!((pct - 50.0).abs() < 0.01);
        assert!((compute_ram_percent(0, 0) - 0.0).abs() < 0.01);
        assert!((compute_swap_percent(2048, 1229) - 60.009).abs() < 0.1);
        assert!((compute_swap_percent(0, 0) - 0.0).abs() < 0.01);
    }

    #[test]
    fn escalates_to_performance_after_two_consecutive_high_cycles() {
        let mut sm = AdaptiveStateMachine::new(AdaptiveMode::Aesthetic, HysteresisConfig::default());
        let t0 = Instant::now();

        // Siklus 1 RAM >= 75%: belum berpindah
        assert_eq!(sm.evaluate(m(76.0, 10.0), t0), None);
        assert_eq!(sm.current_mode(), AdaptiveMode::Aesthetic);

        // Siklus 2 RAM >= 75%: pindah ke Performance
        assert_eq!(
            sm.evaluate(m(78.0, 10.0), t0 + Duration::from_secs(3)),
            Some(AdaptiveMode::Performance)
        );
        assert_eq!(sm.current_mode(), AdaptiveMode::Performance);
    }

    #[test]
    fn escalates_on_high_swap_pressure_even_if_ram_below_75() {
        let mut sm = AdaptiveStateMachine::new(AdaptiveMode::Aesthetic, HysteresisConfig::default());
        let t0 = Instant::now();

        assert_eq!(sm.evaluate(m(65.0, 62.0), t0), None);
        assert_eq!(
            sm.evaluate(m(66.0, 65.0), t0 + Duration::from_secs(3)),
            Some(AdaptiveMode::Performance)
        );
    }

    #[test]
    fn recovers_to_aesthetic_only_after_three_consecutive_low_cycles_and_cooldown() {
        let mut sm = AdaptiveStateMachine::new(AdaptiveMode::Aesthetic, HysteresisConfig::default());
        let t0 = Instant::now();

        // Naik ke Performance pada t+3s
        assert_eq!(sm.evaluate(m(80.0, 20.0), t0), None);
        assert_eq!(
            sm.evaluate(m(82.0, 20.0), t0 + Duration::from_secs(3)),
            Some(AdaptiveMode::Performance)
        );

        // Selama masih dalam cooldown (< 15 detik sejak t+3s), 3 siklus rendah TIDAK boleh memicu transisi
        assert_eq!(sm.evaluate(m(50.0, 20.0), t0 + Duration::from_secs(6)), None);
        assert_eq!(sm.evaluate(m(50.0, 20.0), t0 + Duration::from_secs(9)), None);
        assert_eq!(sm.evaluate(m(50.0, 20.0), t0 + Duration::from_secs(12)), None);
        assert_eq!(sm.current_mode(), AdaptiveMode::Performance);

        // Setelah cooldown 15 detik berlalu (>= t+18s), siklus rendah berikutnya langsung pulih
        assert_eq!(
            sm.evaluate(m(55.0, 35.0), t0 + Duration::from_secs(18)),
            Some(AdaptiveMode::Aesthetic)
        );
        assert_eq!(sm.current_mode(), AdaptiveMode::Aesthetic);
    }

    #[test]
    fn does_not_recover_if_swap_remains_above_40_percent() {
        let mut sm = AdaptiveStateMachine::new(AdaptiveMode::Performance, HysteresisConfig::default());
        let t0 = Instant::now();

        for i in 0..5u64 {
            assert_eq!(
                sm.evaluate(m(50.0, 45.0), t0 + Duration::from_secs(i * 3)),
                None
            );
        }
        assert_eq!(sm.current_mode(), AdaptiveMode::Performance);
    }

    #[test]
    fn no_flapping_at_70_percent_deadband_in_either_mode() {
        let t0 = Instant::now();

        let mut sm_a = AdaptiveStateMachine::new(AdaptiveMode::Aesthetic, HysteresisConfig::default());
        for i in 0..10u64 {
            // Sesekali menyentuh 76% lalu kembali ke 70% (tidak 2x berturut-turut)
            let ram = if i % 2 == 0 { 70.0 } else { 76.0 };
            assert_eq!(
                sm_a.evaluate(m(ram, 30.0), t0 + Duration::from_secs(i * 3)),
                None
            );
        }
        assert_eq!(sm_a.current_mode(), AdaptiveMode::Aesthetic);

        let mut sm_p =
            AdaptiveStateMachine::new(AdaptiveMode::Performance, HysteresisConfig::default());
        for i in 0..10u64 {
            let ram = if i % 3 == 0 { 70.0 } else { 58.0 };
            assert_eq!(
                sm_p.evaluate(m(ram, 25.0), t0 + Duration::from_secs(i * 3)),
                None
            );
        }
        assert_eq!(sm_p.current_mode(), AdaptiveMode::Performance);
    }

    #[test]
    fn manual_override_and_reset_cooldown_work_predictably() {
        let mut sm = AdaptiveStateMachine::new(AdaptiveMode::Aesthetic, HysteresisConfig::default());
        let t0 = Instant::now();

        assert_eq!(
            sm.set_override(OverrideMode::ForcePerformance, t0),
            Some(AdaptiveMode::Performance)
        );
        // Meskipun RAM sangat rendah, tetap terkunci di Performance
        for i in 1..=5u64 {
            assert_eq!(
                sm.evaluate(m(20.0, 0.0), t0 + Duration::from_secs(i * 5)),
                None
            );
        }
        assert_eq!(sm.current_mode(), AdaptiveMode::Performance);

        // Paksa Aesthetic langsung berpindah tanpa terhalang cooldown
        assert_eq!(
            sm.set_override(OverrideMode::ForceAesthetic, t0 + Duration::from_secs(26)),
            Some(AdaptiveMode::Aesthetic)
        );
        assert_eq!(
            sm.evaluate(m(95.0, 90.0), t0 + Duration::from_secs(29)),
            None
        );

        // Kembali ke Auto sekaligus mereset cooldown, sehingga 2 siklus tinggi langsung bereaksi
        assert_eq!(
            sm.set_override(OverrideMode::Auto, t0 + Duration::from_secs(30)),
            None
        );
        assert!(!sm.in_cooldown(t0 + Duration::from_secs(30)));
        assert_eq!(
            sm.evaluate(m(80.0, 10.0), t0 + Duration::from_secs(30)),
            None
        );
        assert_eq!(
            sm.evaluate(m(81.0, 10.0), t0 + Duration::from_secs(33)),
            Some(AdaptiveMode::Performance)
        );

        // Uji reset_cooldown eksplisit
        assert!(sm.in_cooldown(t0 + Duration::from_secs(34)));
        sm.reset_cooldown();
        assert!(!sm.in_cooldown(t0 + Duration::from_secs(34)));
    }
}
