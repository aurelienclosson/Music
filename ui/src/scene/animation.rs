//! On-demand animation clock ensuring strictly 0% idle CPU when no animation is active.

use std::time::{Duration, Instant};

/// Standard foreground animation cadence (`~60 Hz`) while visible and animating.
pub const ACTIVE_ANIMATION_INTERVAL_MS: u32 = 16;
/// Low-power background animation cadence (`4 Hz`) while minimized so audio EOF/next-track
/// advances cleanly with `< 0.5%` CPU overhead.
pub const MINIMIZED_ANIMATION_INTERVAL_MS: u32 = 250;

/// Tracks active animation demand and monotonic frame deltas.
///
/// The platform event loop inspects [`AnimationClock::is_active`] after each frame; when `false`,
/// the OS message loop sleeps completely until external input or background wakeup arrives.
#[derive(Debug)]
pub struct AnimationClock {
    active_this_frame: bool,
    last_frame: Option<Instant>,
    elapsed_secs: f64,
    last_dt_secs: f32,
}

impl Default for AnimationClock {
    fn default() -> Self {
        Self::new()
    }
}

impl AnimationClock {
    pub fn new() -> Self {
        Self {
            active_this_frame: false,
            last_frame: None,
            elapsed_secs: 0.0,
            last_dt_secs: 0.0,
        }
    }

    /// Marks the current frame as needing a follow-up animation tick.
    #[inline]
    pub fn request_frame(&mut self) {
        self.active_this_frame = true;
    }

    /// Clears the per-frame demand flag at the start of a new render pass.
    #[inline]
    pub fn begin_frame(&mut self) {
        self.active_this_frame = false;
    }

    /// Advances the clock on a real frame tick, clamping `dt` to avoid jumps after idle sleep.
    pub fn tick(&mut self, now: Instant) -> f32 {
        let dt = match self.last_frame {
            Some(prev) => now.saturating_duration_since(prev).as_secs_f32().clamp(0.0, 0.05),
            None => 1.0 / 120.0,
        };
        self.last_frame = Some(now);
        self.last_dt_secs = dt;
        self.elapsed_secs += f64::from(dt);
        dt
    }

    /// Advances the clock by a deterministic synthetic delta (for headless unit tests).
    pub fn tick_deterministic(&mut self, delta: Duration) -> f32 {
        let dt = delta.as_secs_f32().clamp(0.0, 0.1);
        self.last_dt_secs = dt;
        self.elapsed_secs += f64::from(dt);
        dt
    }

    /// Resets the last timestamp when going idle so resuming never produces a huge delta.
    #[inline]
    pub fn mark_idle(&mut self) {
        self.last_frame = None;
        self.last_dt_secs = 0.0;
    }

    #[inline]
    pub const fn is_active(&self) -> bool {
        self.active_this_frame
    }

    #[inline]
    pub const fn last_dt(&self) -> f32 {
        self.last_dt_secs
    }

    #[inline]
    pub const fn elapsed_secs(&self) -> f64 {
        self.elapsed_secs
    }

    /// Computes the OS animation timer cadence (`16 ms` visible, `250 ms` minimized, `None` idle).
    #[inline]
    pub const fn desired_interval_ms(want_active: bool, minimized: bool) -> Option<u32> {
        if !want_active {
            None
        } else if minimized {
            Some(MINIMIZED_ANIMATION_INTERVAL_MS)
        } else {
            Some(ACTIVE_ANIMATION_INTERVAL_MS)
        }
    }
}

/// Frame-rate-independent exponential smoothing value (`dt`-independent) that settles cleanly to
/// its exact target and stops requesting frames (`0%` idle CPU).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SmoothFloat {
    current: f32,
    target: f32,
    speed: f32,
    epsilon: f32,
}

impl SmoothFloat {
    pub const fn new(initial: f32, speed: f32) -> Self {
        Self {
            current: initial,
            target: initial,
            speed,
            epsilon: 0.002,
        }
    }

    #[inline]
    pub const fn value(&self) -> f32 {
        self.current
    }

    #[inline]
    pub const fn target(&self) -> f32 {
        self.target
    }

    #[inline]
    pub fn is_moving(&self) -> bool {
        (self.target - self.current).abs() > self.epsilon
    }

    #[inline]
    pub fn set_target(&mut self, target: f32) {
        if target.is_finite() {
            self.target = target;
        }
    }

    #[inline]
    pub fn snap(&mut self, value: f32) {
        if value.is_finite() {
            self.current = value;
            self.target = value;
        }
    }

    /// Advances exponentially toward `target`. Returns `true` if still moving after this step.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let diff = self.target - self.current;
        if diff.abs() <= self.epsilon {
            self.current = self.target;
            return false;
        }
        let dt = dt_secs.clamp(0.0, 0.05);
        let alpha = 1.0 - (-self.speed * dt).exp();
        self.current += diff * alpha;
        if (self.target - self.current).abs() <= self.epsilon {
            self.current = self.target;
            false
        } else {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_clock_is_idle_by_default_and_activates_only_on_demand() {
        let mut clock = AnimationClock::new();
        assert!(!clock.is_active());

        clock.begin_frame();
        assert!(!clock.is_active());

        clock.request_frame();
        assert!(clock.is_active());
        let dt = clock.tick_deterministic(Duration::from_millis(16));
        assert!((dt - 0.016).abs() < 1e-4);

        // Next frame without request_frame returns to 0% idle.
        clock.begin_frame();
        assert!(!clock.is_active());
    }

    #[test]
    fn animation_timer_cadence_throttles_when_minimized_and_disarms_when_idle() {
        assert_eq!(AnimationClock::desired_interval_ms(false, false), None);
        assert_eq!(AnimationClock::desired_interval_ms(false, true), None);
        assert_eq!(
            AnimationClock::desired_interval_ms(true, false),
            Some(ACTIVE_ANIMATION_INTERVAL_MS)
        );
        assert_eq!(
            AnimationClock::desired_interval_ms(true, true),
            Some(MINIMIZED_ANIMATION_INTERVAL_MS)
        );
    }
}
