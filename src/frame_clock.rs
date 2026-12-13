use std::num::NonZeroU64;
use std::time::Duration;

use crate::utils::get_monotonic_time;

/// Frames between budget decreases while every frame makes its vblank.
const BUDGET_DECAY_FRAMES: u32 = 30;
const BUDGET_STEP_UP: Duration = Duration::from_micros(1000);
const BUDGET_STEP_DOWN: Duration = Duration::from_micros(250);
/// Kept above the slowest recent render, for the commit to reach the display.
const BUDGET_MARGIN: Duration = Duration::from_micros(1500);
/// Kept above a budget that missed its vblank. The J713 panel through DCP misses below about
/// 2.6 ms at 60 Hz with renders of 0.2-0.5 ms (measured on VT3 with vkmark fifo).
const MISS_MARGIN: Duration = Duration::from_micros(500);
/// On-time frames before the missed budget is probed again, a step lower.
const MISS_AGE_FRAMES: u32 = 3600;

#[derive(Debug)]
pub struct FrameClock {
    last_presentation_time: Option<Duration>,
    refresh_interval_ns: Option<NonZeroU64>,
    vrr: bool,
    /// How long before its vblank a frame starts rendering: grows by a step on a frame that
    /// missed its vblank, shrinks by a step after BUDGET_DECAY_FRAMES frames that all made it,
    /// down to the slowest recent render (redraw start to queued) plus BUDGET_MARGIN and to
    /// the last missed budget plus MISS_MARGIN.
    budget: Duration,
    on_time: u32,
    /// The budget that last missed plus MISS_MARGIN, lowered a step every MISS_AGE_FRAMES
    /// on-time frames.
    missed: Duration,
    since_miss: u32,
    /// The slowest render of each of the last two decay windows.
    slowest: [Duration; 2],
    /// The redraw in progress started at the render deadline; the queued frame did.
    armed: bool,
    queued_at_deadline: bool,
}

impl FrameClock {
    pub fn new(refresh_interval: Option<Duration>, vrr: bool) -> Self {
        let refresh_interval_ns = if let Some(interval) = &refresh_interval {
            assert_eq!(interval.as_secs(), 0);
            Some(NonZeroU64::new(interval.subsec_nanos().into()).unwrap())
        } else {
            None
        };

        Self {
            last_presentation_time: None,
            refresh_interval_ns,
            vrr,
            budget: refresh_interval.map_or(Duration::ZERO, |r| r / 2),
            on_time: 0,
            missed: Duration::ZERO,
            since_miss: 0,
            slowest: [Duration::ZERO; 2],
            armed: false,
            queued_at_deadline: false,
        }
    }

    /// When to start rendering for the next vblank, if later than now: next presentation time
    /// minus the budget. None with VRR or an unknown refresh rate, which render at once.
    pub fn render_deadline(&self) -> Option<Duration> {
        if self.vrr || self.refresh_interval_ns.is_none() || self.last_presentation_time.is_none() {
            return None;
        }
        let deadline = self.next_presentation_time().checked_sub(self.budget)?;
        (deadline > get_monotonic_time()).then_some(deadline)
    }

    pub fn budget(&self) -> Duration {
        self.budget
    }

    /// The render deadline came: the next redraw starts there.
    pub fn arm(&mut self) {
        self.armed = true;
    }

    /// Whether the redraw starting now came at the render deadline.
    pub fn take_armed(&mut self) -> bool {
        std::mem::take(&mut self.armed)
    }

    /// A frame was queued `duration` after its redraw started; `at_deadline` from take_armed.
    /// Only frames started at the deadline say whether the budget holds.
    pub fn rendered(&mut self, duration: Duration, at_deadline: bool) {
        self.slowest[1] = self.slowest[1].max(duration);
        self.queued_at_deadline = at_deadline;
    }

    /// A queued frame for `target` was presented at `presentation_time`.
    pub fn frame_presented(&mut self, presentation_time: Duration, target: Duration) {
        let (Some(refresh), false, true) = (
            self.refresh_interval(),
            presentation_time.is_zero(),
            std::mem::take(&mut self.queued_at_deadline),
        ) else {
            return;
        };
        if presentation_time > target + refresh / 2 {
            self.missed = self.missed.max(self.budget + MISS_MARGIN);
            self.since_miss = 0;
            self.budget = (self.budget + BUDGET_STEP_UP).min(refresh);
            self.on_time = 0;
            debug!(budget = ?self.budget, late = ?(presentation_time - target), "frame missed its vblank");
            return;
        }
        self.on_time += 1;
        self.since_miss += 1;
        if self.since_miss >= MISS_AGE_FRAMES {
            self.since_miss = 0;
            self.missed = self.missed.saturating_sub(BUDGET_STEP_DOWN);
        }
        if self.on_time >= BUDGET_DECAY_FRAMES {
            self.on_time = 0;
            let floor = (self.slowest[0].max(self.slowest[1]) + BUDGET_MARGIN).max(self.missed);
            self.slowest = [self.slowest[1], Duration::ZERO];
            self.budget = self.budget.saturating_sub(BUDGET_STEP_DOWN).max(floor).min(refresh);
            debug!(budget = ?self.budget, ?floor, "frame budget");
        }
    }

    pub fn refresh_interval(&self) -> Option<Duration> {
        self.refresh_interval_ns
            .map(|r| Duration::from_nanos(r.get()))
    }

    pub fn set_vrr(&mut self, vrr: bool) {
        if self.vrr == vrr {
            return;
        }

        self.vrr = vrr;
        self.last_presentation_time = None;
        self.on_time = 0;
    }

    pub fn vrr(&self) -> bool {
        self.vrr
    }

    pub fn presented(&mut self, presentation_time: Duration) {
        if presentation_time.is_zero() {
            // Not interested in these.
            return;
        }

        self.last_presentation_time = Some(presentation_time);
    }

    pub fn next_presentation_time(&self) -> Duration {
        let mut now = get_monotonic_time();

        let Some(refresh_interval_ns) = self.refresh_interval_ns else {
            return now;
        };
        let Some(last_presentation_time) = self.last_presentation_time else {
            return now;
        };

        let refresh_interval_ns = refresh_interval_ns.get();

        if now <= last_presentation_time {
            // Got an early VBlank.
            let orig_now = now;
            now += Duration::from_nanos(refresh_interval_ns);

            if now < last_presentation_time {
                // Not sure when this can happen.
                error!(
                    now = ?orig_now,
                    ?last_presentation_time,
                    "got a 2+ early VBlank, {:?} until presentation",
                    last_presentation_time - now,
                );
                now = last_presentation_time + Duration::from_nanos(refresh_interval_ns);
            }
        }

        let since_last = now - last_presentation_time;
        let since_last_ns =
            since_last.as_secs() * 1_000_000_000 + u64::from(since_last.subsec_nanos());
        let to_next_ns = (since_last_ns / refresh_interval_ns + 1) * refresh_interval_ns;

        // If VRR is enabled and more than one frame passed since last presentation, assume that we
        // can present immediately.
        if self.vrr && to_next_ns > refresh_interval_ns {
            now
        } else {
            last_presentation_time + Duration::from_nanos(to_next_ns)
        }
    }
}
