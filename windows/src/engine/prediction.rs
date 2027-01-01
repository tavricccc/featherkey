//! Live prediction: queueing jobs for the worker and applying their results.
use super::*;

/// Far longer than a row takes. A later one is asked for again by the shell's poll.
const ROW_WAIT: std::time::Duration = std::time::Duration::from_millis(20);

impl Engine {
    pub fn prediction_ready(&mut self) -> bool {
        if let Some(remote) = self.remote.as_mut() {
            return remote.prediction_ready();
        }
        self.predictions.as_ref().is_some_and(|r| r.ready())
    }
    pub(super) fn set_prediction_worker(&mut self, on: bool) -> Option<Snapshot> {
        if self.handle.is_null() {
            return None;
        }
        if on && self.predictions.is_none() {
            self.predictions = Some(crate::prediction_worker::Runner::new()?);
        }
        // SAFETY: `self.handle` was checked above and is owned exclusively by `self`.
        if unsafe { shanjie_engine_set_pred_async(self.handle, (on && !self.replaying) as u32) }
            != 0
        {
            return None;
        }
        self.prediction_async = on;
        Some(Snapshot::default())
    }
    pub(crate) fn set_prediction_notification(
        &mut self,
        window: u64,
        owner: u32,
    ) -> Option<Snapshot> {
        let notification = if window == 0 {
            None
        } else {
            crate::prediction_worker::Notification::for_window(
                window,
                owner,
                crate::prediction_worker::READY_MESSAGE,
            )
        };
        let accepted = window == 0 || notification.is_some();
        // HWNDs on another desktop cannot be validated from the resident process.
        // No message is sent there; the host can continue polling the same job.
        if !accepted {
            if let Some(runner) = &self.predictions {
                runner.notify(None);
            }
            return Some(Snapshot::default());
        }
        if self.predictions.is_none() {
            self.predictions = Some(crate::prediction_worker::Runner::new()?);
        }
        self.predictions.as_ref().unwrap().notify(notification);
        Some(Snapshot {
            handled: true,
            ..Snapshot::default()
        })
    }
    pub(super) fn queue_prediction(&mut self, out: &mut Snapshot) {
        let Some(runner) = &self.predictions else {
            return;
        };
        let mut pending = 0;
        // SAFETY: `self.handle` is a live engine owned exclusively by `self`, and the output slot is exclusive.
        if unsafe { shanjie_engine_pred_pending(self.handle, &mut pending) } != 0 {
            return;
        }
        out.prediction_pending = pending != 0;
        let mut job = ptr::null_mut();
        // SAFETY: `self.handle` is a live engine owned exclusively by `self`; a returned job is owned by the caller.
        let code = unsafe { shanjie_engine_pred_take(self.handle, &mut job) };
        if code == 0 && !job.is_null() {
            runner.queue(crate::prediction_worker::Job(job));
        } else if pending == 0 {
            runner.discard();
        }
    }
    pub(super) fn apply_prediction(&mut self) -> Option<Snapshot> {
        // Wait before taking the learning lock, which other sessions' keys need.
        if let Some(runner) = &self.predictions {
            runner.settle(ROW_WAIT);
        }
        // Acquire/reload learning before taking the job or mutating the engine.
        if !self.begin(250) {
            return None;
        }
        let result = (|| {
            let finished = self.predictions.as_ref().and_then(|r| r.take());
            let Some((job, code)) = finished else {
                let mut out = self.last.clone();
                out.commit.clear();
                return Some(out);
            };
            if code != 0 {
                // A failed job owns no result. Future input uses the core's synchronous catch-up.
                self.prediction_async = false;
                // SAFETY: `self.handle` is a live engine owned exclusively by `self`.
                unsafe {
                    shanjie_engine_set_pred_async(self.handle, 0);
                }
                self.predictions.as_ref().unwrap().discard();
                self.last.prediction_pending = false;
                let mut out = self.last.clone();
                out.commit.clear();
                return Some(out);
            }
            let mut raw = ptr::null_mut();
            // SAFETY: `self.handle` is a live engine owned exclusively by `self`, the job is owned here, and the output slot is exclusive.
            let code = unsafe { shanjie_engine_pred_apply(self.handle, job.0, &mut raw) };
            #[cfg(any(test, feature = "input-diagnostics"))]
            self.predictions.as_ref().unwrap().applied(code == 0);
            if code == SHANJIE_NO_CHANGE {
                let mut out = self.last.clone();
                out.commit.clear();
                self.queue_prediction(&mut out);
                self.last.prediction_pending = out.prediction_pending;
                return Some(out);
            }
            self.invoke(|_, out| {
                // SAFETY: `invoke` passes a valid, exclusive output slot.
                unsafe {
                    *out = raw;
                }
                code
            })
        })();
        self.end();
        result
    }
    #[cfg(feature = "input-diagnostics")]
    pub fn prediction_stats(&self) -> serde_json::Value {
        let stats = self
            .predictions
            .as_ref()
            .map(|r| r.stats())
            .unwrap_or_default();
        let mut catch_ups = 0;
        if !self.handle.is_null() {
            // SAFETY: `self.handle` was checked above and is owned exclusively by `self`.
            unsafe {
                shanjie_engine_pred_catch_ups(self.handle, &mut catch_ups);
            }
        }
        serde_json::json!({"started":stats.started,"finished":stats.finished,"failed":stats.failed,"notifications_failed":stats.notifications_failed,"dropped":stats.dropped,
            "applied":stats.applied,"max_waiting":stats.max_waiting,"catch_ups":catch_ups})
    }
}
