//! Pure equal-power (`cos`/`sin`) dual-deck crossfade math and deterministic state machine.
//!
//! Enforces constant perceived loudness (`out_gain^2 + in_gain^2 == 1.0`), buffer-wait safety
//! (never fades the outgoing track into dead silence while the incoming track buffers), pause
//! freezing (pausing during a fade halts progress without dropping volume or killing the outgoing
//! deck), and rollback recovery if the incoming stream fails to start or errors mid-fade.

use std::f64::consts::FRAC_PI_2;
use std::time::{Duration, Instant};

/// Step interval for background equal-power volume updates (25 Hz).
pub const FADE_STEP: Duration = Duration::from_millis(40);
/// Maximum time to wait for the incoming deck to report `loaded` before beginning the ramp.
pub const MAX_BUFFER_WAIT: Duration = Duration::from_secs(5);
/// Grace period after initiating a load before treating an inactive incoming deck as failed.
pub const STARTUP_FAIL_GRACE: Duration = Duration::from_millis(500);

/// Computes `(progress, out_gain, in_gain)` along an equal-power (`cos` / `sin`) curve.
///
/// For any non-finite or `<= 0.0` `duration_secs`, returns an instant cut `(1.0, 0.0, 1.0)`.
pub fn equal_power_gains(elapsed_secs: f64, duration_secs: f64) -> (f64, f64, f64) {
    if !duration_secs.is_finite() || duration_secs <= 0.0 {
        return (1.0, 0.0, 1.0);
    }
    let safe_elapsed = if elapsed_secs.is_finite() {
        elapsed_secs.max(0.0)
    } else {
        0.0
    };
    let progress = (safe_elapsed / duration_secs).clamp(0.0, 1.0);
    let angle = progress * FRAC_PI_2;
    (progress, angle.cos(), angle.sin())
}

/// Converts canonical `0..=100` UI volume + `muted` flag into a smooth perceptual `libmpv` scale.
pub fn perceptual_mpv_volume(volume: u8, muted: bool) -> f64 {
    if muted {
        return 0.0;
    }
    let v = (f64::from(volume.min(100)) / 100.0).clamp(0.0, 1.0);
    v * v * 100.0
}

/// Lifecycle phase of an active dual-deck crossfade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossfadePhase {
    WaitingForIncoming,
    Ramping,
}

/// Outcome returned by a single [`CrossfadeState::step`] evaluation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CrossfadeTick {
    /// Incoming deck is still buffering; keep outgoing deck at full volume and wait.
    Wait,
    /// Apply the equal-power volume multipliers to outgoing and incoming decks.
    Apply { out_gain: f64, in_gain: f64 },
    /// Ramp reached `progress == 1.0`; stop outgoing deck and promote incoming deck to full volume.
    Complete,
    /// Incoming deck failed before or during the ramp; stop incoming and restore outgoing deck.
    Rollback,
}

/// Stateful dual-deck equal-power crossfade tracker.
#[derive(Debug, Clone)]
pub struct CrossfadeState {
    pub generation: u64,
    pub outgoing_slot: usize,
    pub incoming_slot: usize,
    pub duration_secs: f64,
    pub elapsed_secs: f64,
    pub phase: CrossfadePhase,
    pub started_at: Instant,
    pub last_tick: Instant,
    pub out_gain: f64,
    pub in_gain: f64,
}

impl CrossfadeState {
    /// Creates a new crossfade starting in `WaitingForIncoming` so outgoing audio stays audible
    /// until the incoming deck has buffered and started.
    pub fn new(
        generation: u64,
        outgoing_slot: usize,
        incoming_slot: usize,
        duration_secs: f64,
        now: Instant,
    ) -> Self {
        Self {
            generation,
            outgoing_slot,
            incoming_slot,
            duration_secs,
            elapsed_secs: 0.0,
            phase: CrossfadePhase::WaitingForIncoming,
            started_at: now,
            last_tick: now,
            out_gain: 1.0,
            in_gain: 0.0,
        }
    }

    /// Advances the crossfade state machine deterministically to `now`.
    pub fn step(
        &mut self,
        now: Instant,
        incoming_loaded: bool,
        incoming_failed: bool,
        incoming_active: bool,
        paused: bool,
    ) -> CrossfadeTick {
        if !self.duration_secs.is_finite() || self.duration_secs <= 0.0 {
            self.out_gain = 0.0;
            self.in_gain = 1.0;
            return CrossfadeTick::Complete;
        }

        if self.phase == CrossfadePhase::WaitingForIncoming {
            if incoming_loaded {
                self.phase = CrossfadePhase::Ramping;
                self.elapsed_secs = 0.0;
                self.last_tick = now;
            } else if incoming_failed
                || (!incoming_active && now.duration_since(self.started_at) > STARTUP_FAIL_GRACE)
            {
                return CrossfadeTick::Rollback;
            } else if now.duration_since(self.started_at) >= MAX_BUFFER_WAIT {
                self.phase = CrossfadePhase::Ramping;
                self.elapsed_secs = 0.0;
                self.last_tick = now;
            } else {
                return CrossfadeTick::Wait;
            }
        }

        if incoming_failed || !incoming_active {
            return CrossfadeTick::Rollback;
        }

        let dt = now
            .duration_since(self.last_tick)
            .as_secs_f64()
            .clamp(0.0, 0.25);
        self.last_tick = now;

        if !paused {
            self.elapsed_secs = (self.elapsed_secs + dt).min(self.duration_secs);
        }

        let (progress, out_gain, in_gain) =
            equal_power_gains(self.elapsed_secs, self.duration_secs);
        self.out_gain = out_gain;
        self.in_gain = in_gain;

        if progress >= 1.0 {
            CrossfadeTick::Complete
        } else {
            CrossfadeTick::Apply { out_gain, in_gain }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_power_gains_preserve_constant_power_and_handle_zero_duration() {
        assert_eq!(equal_power_gains(0.5, 0.0), (1.0, 0.0, 1.0));
        assert_eq!(equal_power_gains(0.5, -2.0), (1.0, 0.0, 1.0));
        assert_eq!(equal_power_gains(0.5, f64::NAN), (1.0, 0.0, 1.0));

        for step in 0..=20 {
            let elapsed = f64::from(step) * 0.2;
            let (progress, out_g, in_g) = equal_power_gains(elapsed, 4.0);
            assert!((0.0..=1.0).contains(&progress));
            let power = out_g * out_g + in_g * in_g;
            assert!((power - 1.0).abs() < 1e-9, "power={power} at step {step}");
        }
    }

    #[test]
    fn perceptual_volume_curve_is_monotonic_and_respects_mute() {
        assert_eq!(perceptual_mpv_volume(78, true), 0.0);
        assert_eq!(perceptual_mpv_volume(0, false), 0.0);
        assert!((perceptual_mpv_volume(50, false) - 25.0).abs() < 1e-6);
        assert!((perceptual_mpv_volume(100, false) - 100.0).abs() < 1e-6);
        assert!((perceptual_mpv_volume(255, false) - 100.0).abs() < 1e-6);
    }

    #[test]
    fn crossfade_state_waits_freezes_on_pause_completes_and_rolls_back_on_failure() {
        let t0 = Instant::now();
        let mut cf = CrossfadeState::new(1, 0, 1, 0.4, t0);

        // Waiting while incoming buffers.
        assert_eq!(
            cf.step(t0 + Duration::from_millis(100), false, false, true, false),
            CrossfadeTick::Wait
        );

        // Incoming becomes loaded -> transitions to Ramping.
        let t1 = t0 + Duration::from_millis(200);
        assert!(matches!(
            cf.step(t1, true, false, true, false),
            CrossfadeTick::Apply { out_gain, in_gain } if (out_gain - 1.0).abs() < 1e-6 && in_gain.abs() < 1e-6
        ));

        // Advance 200ms -> midpoint.
        let t2 = t1 + Duration::from_millis(200);
        let mid = cf.step(t2, true, false, true, false);
        assert!(matches!(mid, CrossfadeTick::Apply { out_gain, in_gain } if (out_gain * out_gain + in_gain * in_gain - 1.0).abs() < 1e-6));
        let paused_elapsed = cf.elapsed_secs;

        // Pausing freezes elapsed progress cleanly.
        let t3 = t2 + Duration::from_millis(200);
        let _ = cf.step(t3, true, false, true, true);
        assert!((cf.elapsed_secs - paused_elapsed).abs() < 1e-9);

        // Resuming finishes the ramp cleanly.
        let t4 = t3 + Duration::from_millis(250);
        assert_eq!(cf.step(t4, true, false, true, false), CrossfadeTick::Complete);

        // Startup failure grace rollback.
        let mut failing = CrossfadeState::new(2, 0, 1, 2.0, t0);
        assert_eq!(
            failing.step(t0 + Duration::from_millis(600), false, false, false, false),
            CrossfadeTick::Rollback
        );

        // 5-second buffer timeout starts ramp even if loaded flag never arrived.
        let mut timeout_cf = CrossfadeState::new(3, 0, 1, 2.0, t0);
        assert!(matches!(
            timeout_cf.step(t0 + MAX_BUFFER_WAIT, false, false, true, false),
            CrossfadeTick::Apply { .. }
        ));

        // Mid-fade error triggers rollback.
        assert_eq!(
            timeout_cf.step(
                t0 + MAX_BUFFER_WAIT + Duration::from_millis(40),
                true,
                true,
                true,
                false,
            ),
            CrossfadeTick::Rollback
        );
    }
}
