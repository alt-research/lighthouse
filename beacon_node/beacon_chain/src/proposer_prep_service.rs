use crate::{BeaconChain, BeaconChainTypes};
use slot_clock::SlotClock;
use std::sync::Arc;
use std::time::Duration;
use task_executor::TaskExecutor;
use tokio::time::sleep;
use tracing::{debug, error};

/// Spawns a routine which ensures the EL is provided advance notice of any block producers.
///
/// This routine will run once per slot, at `chain.prepare_payload_lookahead()`
/// before the start of each slot.
///
/// The service will not be started if there is no `execution_layer` on the `chain`.
pub fn start_proposer_prep_service<T: BeaconChainTypes>(
    executor: TaskExecutor,
    chain: Arc<BeaconChain<T>>,
) {
    // Avoid spawning the service if there's no EL, it'd have nothing to prepare.
    if chain.execution_layer.is_some() {
        executor.clone().spawn(
            async move { proposer_prep_service(executor, chain).await },
            "proposer_prep_service",
        );
    }
}

/// Loop indefinitely, calling `BeaconChain::prepare_beacon_proposer_async` at an interval.
async fn proposer_prep_service<T: BeaconChainTypes>(
    executor: TaskExecutor,
    chain: Arc<BeaconChain<T>>,
) {
    let slot_duration = chain.slot_clock.slot_duration();

    loop {
        match chain.slot_clock.duration_to_next_slot() {
            Some(duration) => {
                let additional_delay =
                    slot_duration.saturating_sub(chain.config.prepare_payload_lookahead);
                sleep(duration + additional_delay).await;

                // A monotonic timer can wake before the wall-clock lookahead. The
                // engine update is gated on that lookahead, so firing early would
                // defer the entire payload build until the fork-choice fallback.
                if chain.spec.consensus_profile == types::ConsensusProfile::Public8288 {
                    while let Some(wait) =
                        public_prep_delay(&chain.slot_clock, chain.config.prepare_payload_lookahead)
                    {
                        sleep(wait).await;
                    }
                }

                debug!("Proposer prepare routine firing");

                let inner_chain = chain.clone();
                executor.spawn(
                    async move {
                        if let Ok(current_slot) = inner_chain.slot() {
                            if let Err(e) = inner_chain.prepare_beacon_proposer(current_slot).await
                            {
                                error!(
                                    error = ?e,
                                    "Proposer prepare routine failed"
                                );
                            }
                        } else {
                            debug!("No slot for proposer prepare routine");
                        }
                    },
                    "proposer_prep_update",
                );
            }
            None => {
                error!("Failed to read slot clock");
                // If we can't read the slot clock, just wait another slot.
                sleep(slot_duration).await;
            }
        };
    }
}

/// Re-evaluate the same threshold as prepare_beacon_proposer, without
/// dispatching an early update or retaining a stale slot across a sleep.
fn public_prep_delay<T: SlotClock>(clock: &T, lookahead: Duration) -> Option<Duration> {
    // A zero lookahead explicitly disables early preparation. Waiting for a
    // next-slot duration of exactly zero would keep rolling the target forward.
    if lookahead.is_zero() {
        return None;
    }
    let remaining = clock.duration_to_next_slot()?;
    let wait = remaining.checked_sub(lookahead)?;
    (!wait.is_zero()).then_some(wait)
}

#[cfg(test)]
mod tests {
    use super::*;
    use slot_clock::ManualSlotClock;
    use types::Slot;

    #[test]
    fn public_prep_rechecks_the_lookahead_after_an_early_wake() {
        let slot = Duration::from_secs(4);
        let clock = ManualSlotClock::new(Slot::new(0), Duration::ZERO, slot);
        let lookahead = slot / 3;
        clock.set_slot(249);
        clock.advance_time(slot - lookahead - Duration::from_millis(2));
        assert_eq!(
            public_prep_delay(&clock, lookahead),
            Some(Duration::from_millis(2))
        );
        clock.advance_time(Duration::from_millis(1));
        assert_eq!(
            public_prep_delay(&clock, lookahead),
            Some(Duration::from_millis(1))
        );
        clock.advance_time(Duration::from_millis(1));
        assert_eq!(public_prep_delay(&clock, lookahead), None);
        clock.advance_time(Duration::from_millis(4));
        assert_eq!(public_prep_delay(&clock, lookahead), None);
        clock.set_slot(250);
        assert_eq!(public_prep_delay(&clock, lookahead), Some(slot - lookahead));
        assert_eq!(public_prep_delay(&clock, slot), None);
        assert_eq!(public_prep_delay(&clock, Duration::ZERO), None);
    }
}
