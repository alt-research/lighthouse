//! Slot-end cancellation for local PQ duties, without changing legacy publication policy.
use parking_lot::Mutex;
use slot_clock::SlotClock;
use std::future::Future;
use tokio::time::{Instant, timeout_at};
use validator_store::{DutyValidity, Error};

/// One guard per routine. Once invalid, retries cannot revive it after a clock adjustment.
/// The monotonic deadline bounds waits; fresh wall-clock reads catch forward clock jumps.
pub(crate) struct PqDuty {
    validity: Option<DutyValidity>,
    kind: &'static str,
    deadline: Option<Instant>,
    wall_deadline: Option<std::time::Duration>,
    failure: Mutex<Option<Error<()>>>,
}

impl PqDuty {
    pub(crate) fn new(
        enabled: bool,
        validity: DutyValidity,
        clock: &impl SlotClock,
        kind: &'static str,
    ) -> Self {
        let (deadline, failure) = if enabled {
            match validity.remaining::<()>(clock).and_then(|remaining| {
                Instant::now()
                    .checked_add(remaining)
                    .ok_or_else(|| Error::Middleware("Duty deadline overflow".into()))
            }) {
                Ok(deadline) => (Some(deadline), None),
                Err(error) => (None, Some(error)),
            }
        } else {
            (None, None)
        };
        if matches!(failure, Some(Error::ExpiredDuty { .. })) {
            validator_metrics::inc_counter_vec(
                &validator_metrics::PQ_EXPIRED_DUTIES_TOTAL,
                &[kind, "publication"],
            );
        }
        Self {
            kind,
            validity: enabled.then_some(validity),
            deadline,
            wall_deadline: None,
            failure: Mutex::new(failure),
        }
    }

    /// Narrow a native duty to a protocol component deadline. Retain both a
    /// monotonic bound and wall-clock checks, and never revive an expired guard.
    pub(crate) fn with_wall_deadline(
        mut self,
        deadline: std::time::Duration,
        clock: &impl SlotClock,
    ) -> Self {
        if self.validity.is_none() {
            return self;
        }
        self.wall_deadline = Some(deadline);
        if let Some(remaining) = clock
            .now_duration()
            .and_then(|now| deadline.checked_sub(now))
            .filter(|remaining| !remaining.is_zero())
            && let Some(bound) = Instant::now().checked_add(remaining)
        {
            self.deadline = Some(self.deadline.map_or(bound, |existing| existing.min(bound)));
        } else {
            self.expire(clock);
        }
        self
    }

    fn expire(&self, clock: &impl SlotClock) -> Error<()> {
        let mut failure = self.failure.lock();
        failure
            .get_or_insert_with(|| {
                validator_metrics::inc_counter_vec(
                    &validator_metrics::PQ_EXPIRED_DUTIES_TOTAL,
                    &[self.kind, "publication"],
                );
                Error::ExpiredDuty {
                    slot: self.validity.map(DutyValidity::slot).unwrap_or_default(),
                    current_slot: clock.now().unwrap_or_default(),
                }
            })
            .clone()
    }

    pub(crate) fn check(&self, clock: &impl SlotClock) -> Result<(), Error<()>> {
        let Some(validity) = self.validity else {
            return Ok(());
        };
        {
            let mut failure = self.failure.lock();
            if let Some(error) = failure.as_ref() {
                return Err(error.clone());
            }
            if let Err(error) = validity.check(clock) {
                if matches!(error, Error::ExpiredDuty { .. }) {
                    validator_metrics::inc_counter_vec(
                        &validator_metrics::PQ_EXPIRED_DUTIES_TOTAL,
                        &[self.kind, "publication"],
                    );
                }
                *failure = Some(error.clone());
                return Err(error);
            }
        }
        if self
            .wall_deadline
            .is_some_and(|deadline| clock.now_duration().is_none_or(|now| now >= deadline))
        {
            return Err(self.expire(clock));
        }
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(self.expire(clock));
        }
        Ok(())
    }

    /// Use for signing/dependency waits, not HTTP publication: submitted requests may complete
    /// after expiry and their outcome must not be misreported as definitively unpublished.
    pub(crate) async fn wait<F: Future>(
        &self,
        clock: &impl SlotClock,
        future: F,
    ) -> Result<F::Output, Error<()>> {
        self.check(clock)?;
        let result = if let Some(deadline) = self.deadline {
            timeout_at(deadline, future)
                .await
                .map_err(|_| self.expire(clock))?
        } else {
            future.await
        };
        self.check(clock)?;
        Ok(result)
    }
}

/// The existing validity policy abandons both signing and publication at the next slot.
/// Recover its UTC bound from the same slot-clock anchor, never from the nominal publish target.
/// If that mapping is unavailable, leave telemetry unfinished rather than inventing a deadline.
pub(crate) fn terminal_reason<E>(
    error: &Error<E>,
    clock: &impl SlotClock,
) -> Option<(&'static str, &'static str, Option<std::time::Duration>)> {
    Some(match error {
        Error::ExpiredDuty { slot, .. } => {
            let deadline = slot
                .as_u64()
                .checked_add(1)
                .map(types::Slot::new)
                .and_then(|next| clock.start_of(next))?;
            ("missed_deadline", "deadline", Some(deadline))
        }
        Error::GreaterThanCurrentSlot { .. } => ("cancelled", "other", None),
        _ => ("failed", "other", None),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use slot_clock::ManualSlotClock;
    use std::time::Duration;
    use types::Slot;

    fn clock() -> ManualSlotClock {
        ManualSlotClock::new(Slot::new(0), Duration::ZERO, Duration::from_secs(12))
    }

    #[test]
    fn expired_duty_reports_policy_slot_end_not_publication_target() {
        let clock = clock();
        let error: Error<()> = Error::ExpiredDuty {
            slot: Slot::new(2),
            current_slot: Slot::new(5),
        };
        let terminal = terminal_reason(&error, &clock).unwrap();
        assert_eq!(
            terminal,
            ("missed_deadline", "deadline", Some(Duration::from_secs(36)))
        );
        // The error can be observed much later, but the original slot-end bound stays unchanged.
        clock.set_current_time(Duration::from_secs(120));
        assert_eq!(terminal_reason(&error, &clock), Some(terminal));
    }

    #[tokio::test]
    async fn signing_wait_expires_without_publishing() {
        tokio::time::pause();
        let clock = clock();
        let duty = PqDuty::new(
            true,
            DutyValidity::CurrentSlot(Slot::new(0)),
            &clock,
            "block",
        );
        let wait = duty.wait(&clock, std::future::pending::<()>());
        tokio::pin!(wait);
        assert!(matches!(wait.await, Err(Error::ExpiredDuty { .. })));
        // Even if wall time stays behind the monotonic timeout, publication cannot restart.
        assert!(matches!(duty.check(&clock), Err(Error::ExpiredDuty { .. })));
    }

    #[tokio::test]
    async fn clock_advance_during_signing_blocks_submission() {
        let clock = clock();
        let duty = PqDuty::new(
            true,
            DutyValidity::CurrentSlot(Slot::new(0)),
            &clock,
            "block",
        );
        let result = duty
            .wait(&clock, async {
                clock.advance_time(Duration::from_secs(12));
            })
            .await;
        assert!(matches!(result, Err(Error::ExpiredDuty { .. })));
        clock.set_current_time(Duration::ZERO);
        assert!(matches!(duty.check(&clock), Err(Error::ExpiredDuty { .. })));
    }

    #[tokio::test]
    async fn current_slot_and_future_preferences_work_but_future_duties_do_not() {
        let clock = clock();
        let current = PqDuty::new(
            true,
            DutyValidity::CurrentSlot(Slot::new(0)),
            &clock,
            "block",
        );
        assert_eq!(current.wait(&clock, async { 42 }).await.unwrap(), 42);
        let preferences = PqDuty::new(
            true,
            DutyValidity::ThroughSlot(Slot::new(2)),
            &clock,
            "block",
        );
        assert!(preferences.check(&clock).is_ok());
        let future = PqDuty::new(
            true,
            DutyValidity::CurrentSlot(Slot::new(2)),
            &clock,
            "block",
        );
        assert!(matches!(
            future.check(&clock),
            Err(Error::GreaterThanCurrentSlot { .. })
        ));
        let legacy = PqDuty::new(
            false,
            DutyValidity::CurrentSlot(Slot::new(2)),
            &clock,
            "block",
        );
        assert!(legacy.check(&clock).is_ok());
    }
    #[test]
    fn component_wall_deadline_rejects_exact_cutoff_and_cannot_revive() {
        let clock = clock();
        let slot = Slot::new(0);
        let duty = PqDuty::new(
            true,
            DutyValidity::CurrentSlot(slot),
            &clock,
            "inclusion_list",
        )
        .with_wall_deadline(Duration::from_secs(9), &clock);
        clock.set_current_time(Duration::from_millis(8999));
        assert!(duty.check(&clock).is_ok());
        clock.set_current_time(Duration::from_secs(9));
        assert!(matches!(duty.check(&clock), Err(Error::ExpiredDuty { .. })));
        clock.set_current_time(Duration::from_secs(8));
        assert!(duty.check(&clock).is_err());
    }
    #[tokio::test]
    async fn component_monotonic_deadline_cancels_stalled_signing_before_slot_end() {
        tokio::time::pause();
        let clock = clock();
        let start = Instant::now();
        let duty = PqDuty::new(
            true,
            DutyValidity::CurrentSlot(Slot::new(0)),
            &clock,
            "inclusion_list",
        )
        .with_wall_deadline(Duration::from_secs(9), &clock);
        assert!(matches!(
            duty.wait(&clock, std::future::pending::<()>()).await,
            Err(Error::ExpiredDuty { .. })
        ));
        // Tokio's paused timer wheel may wake on the next millisecond. The
        // independent check still refuses a completed signature at the exact cutoff.
        let elapsed = Instant::now() - start;
        assert!(elapsed >= Duration::from_secs(9));
        assert!(elapsed <= Duration::from_millis(9001));
        assert!(duty.check(&clock).is_err());
    }
}
