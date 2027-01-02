//! Semantic rerank: the background runner and applying its results to the current output.
use super::*;

pub(super) const DEFAULT_RERANK_WORKER_PRIORITY: THREAD_PRIORITY = THREAD_PRIORITY_NORMAL;

/// A rerank job. It owns its data (S7c-2a section 2.5), so it may outlive the engine; freed once nothing holds it.
pub(super) struct Job(pub(super) *mut ShanjieRerankJob);
// The core makes the job Send and Sync from its fields (ffi.rs F8); only the pointer needs saying so.
// SAFETY: the core job may move between threads.
unsafe impl Send for Job {}
// SAFETY: the core job may be shared between threads.
unsafe impl Sync for Job {}
impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: this owns the job, and nothing uses it after the drop.
        unsafe { shanjie_rerank_free(self.0) }
    }
}
/// Upstream's rerank runner (s7c2b section 2.1): one job at a time off the request thread, and only the latest output's
/// job waits. `latest` counts outputs; a job is kept only while it belongs to the latest one.
#[derive(Default)]
pub(super) struct Reranks {
    pub(super) latest: u64,
    pub(super) waiting: Option<(u64, Arc<Job>)>,
    pub(super) running: Option<u64>,
    pub(super) finished: Option<(u64, Arc<Job>, i32)>,
    pub(super) stop: bool,
    /// The client window told that the latest output's job is done.
    pub(super) notification: Option<crate::prediction_worker::Notification>,
    #[cfg(feature = "rerank-timing")]
    pub(super) latest_tid: Option<u64>,
    #[cfg(feature = "rerank-timing")]
    pub(super) waiting_tid: Option<u64>,
    #[cfg(feature = "rerank-timing")]
    pub(super) running_tid: Option<u64>,
    #[cfg(feature = "rerank-timing")]
    pub(super) finished_tid: Option<u64>,
}
impl Reranks {
    pub(super) fn busy(&self) -> bool {
        self.waiting.is_some() || self.running == Some(self.latest)
    }
    pub(super) fn pending(&self) -> bool {
        self.busy() || self.finished.is_some()
    }
    pub(super) fn discard(&mut self) {
        self.latest += 1;
        self.waiting = None;
        self.finished = None;
        #[cfg(feature = "rerank-timing")]
        {
            self.latest_tid = None;
            self.waiting_tid = None;
            self.finished_tid = None;
        }
    }
}
pub(super) type Runner = Arc<(Mutex<Reranks>, Condvar)>;
fn set_worker_priority() {
    #[cfg(feature = "rerank-timing")]
    {
        let (prio, req_code) =
            crate::rerank_timing::configured_worker_priority(DEFAULT_RERANK_WORKER_PRIORITY.0);
        // SAFETY: the pseudo handle always names the calling thread.
        let set_ok =
            unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY(prio)) }.is_ok();
        crate::rerank_timing::capture_worker_init(req_code, set_ok);
    }
    #[cfg(not(feature = "rerank-timing"))]
    // SAFETY: the pseudo handle always names the calling thread.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), DEFAULT_RERANK_WORKER_PRIORITY);
    }
}
/// Timing of one job on the worker thread, for diagnostic builds only.
#[cfg(feature = "rerank-timing")]
struct RunTiming {
    tid: u64,
    started: i64,
    user: u64,
    kernel: u64,
}
#[cfg(feature = "rerank-timing")]
impl RunTiming {
    fn start(tid: u64) -> Self {
        use crate::rerank_timing::*;
        let (user, kernel) = thread_cpu_times_100ns();
        let started = qpc_now();
        record_span(
            ROLE_CORE,
            EV_WORKER_START,
            started,
            0,
            0,
            tid,
            user,
            kernel,
            0,
            0,
        );
        Self {
            tid,
            started,
            user,
            kernel,
        }
    }
    fn finish(&self, code: i32) {
        use crate::rerank_timing::*;
        let ended = qpc_now();
        let (user, kernel) = thread_cpu_times_100ns();
        let (user, kernel) = (
            user.saturating_sub(self.user),
            kernel.saturating_sub(self.kernel),
        );
        record_span(
            ROLE_CORE,
            EV_WORKER_FINISH,
            self.started,
            ended,
            0,
            self.tid,
            user,
            kernel,
            0,
            code as u16,
        );
    }
    fn outcome(&self, code: i32, latest: bool) {
        use crate::rerank_timing::*;
        let (event, reason) = match (latest, code) {
            (true, 0) => (EV_RESULT_READY, 0),
            (true, _) => (EV_RESULT_DROPPED, DROP_RUN_ERROR),
            (false, _) => (EV_RESULT_DROPPED, DROP_STALE_AFTER_RUN),
        };
        record(ROLE_CORE, event, 0, self.tid, code as u64, 0, 0, reason);
    }
}
pub(super) fn rerank_worker(runner: Runner) {
    set_worker_priority();
    let (slot, signal) = &*runner;
    let mut r = slot.lock().unwrap();
    loop {
        if r.stop {
            return;
        }
        let Some((id, job)) = r.waiting.take() else {
            r = signal.wait(r).unwrap();
            continue;
        };
        r.running = Some(id);
        #[cfg(feature = "rerank-timing")]
        let tid = {
            let tid = r.waiting_tid.take().unwrap_or(0);
            r.running_tid = Some(tid);
            tid
        };
        drop(r);
        #[cfg(feature = "rerank-timing")]
        let timing = RunTiming::start(tid);
        // SAFETY: the shared job stays alive for the call, and only this worker runs it.
        let code = unsafe { shanjie_rerank_run(job.0) };
        #[cfg(feature = "rerank-timing")]
        timing.finish(code);
        r = slot.lock().unwrap();
        r.running = None;
        #[cfg(feature = "rerank-timing")]
        {
            r.running_tid = None;
            timing.outcome(code, id == r.latest);
        }
        if id == r.latest {
            r.finished = Some((id, job, code));
            #[cfg(feature = "rerank-timing")]
            {
                r.finished_tid = Some(tid);
            }
        }
        signal.notify_all();
        if let Some(target) = r.notification.filter(|_| r.finished.is_some()) {
            drop(r);
            // A window that cannot be reached keeps polling.
            target.signal();
            r = slot.lock().unwrap();
        }
    }
}

impl Engine {
    /// From now on a rerank job runs on its own thread after the reply, as upstream runs it off the main thread.
    pub fn rerank_in_background(&mut self) {
        let runner: Runner = Default::default();
        let worker = runner.clone();
        if std::thread::Builder::new()
            .name("Shanjie rerank".into())
            .spawn(move || rerank_worker(worker))
            .is_ok()
        {
            self.reranks = Some(runner);
        }
    }
    /// Posts to `window` of process `owner` when a job finishes. A window that is not its own is not told.
    pub(crate) fn set_rerank_notification(&mut self, window: u64, owner: u32) -> Option<Snapshot> {
        if let Some(runner) = &self.reranks {
            use crate::prediction_worker::{Notification, RERANK_READY_MESSAGE};
            runner.0.lock().unwrap().notification =
                Notification::for_window(window, owner, RERANK_READY_MESSAGE);
        }
        Some(Snapshot::default())
    }
    /// Whether `Op::Rerank` would answer at once: no job of the last output is waiting or running.
    pub fn rerank_ready(&mut self) -> bool {
        if let Some(remote) = self.remote.as_mut() {
            return remote.rerank_ready();
        }
        self.reranks
            .as_ref()
            .is_none_or(|r| !r.0.lock().unwrap().busy())
    }
    #[cfg(feature = "rerank-timing")]
    pub fn current_rerank_job_id(&self) -> Option<u64> {
        if let Some(remote) = self.remote.as_ref() {
            return remote.last_rerank_job_id;
        }
        self.reranks
            .as_ref()
            .and_then(|r| r.0.lock().unwrap().latest_tid)
    }
    /// The core's generation guard drops a result whose composition has changed since the job was taken.
    pub(super) unsafe fn apply_rerank(&mut self, job: &Job, out: &mut Snapshot) -> bool {
        let string = |p| CStr::from_ptr(p).to_str().unwrap().to_owned();
        let mut ranked = ptr::null_mut();
        if shanjie_engine_rerank_apply(self.handle, job.0, &mut ranked) == 0 && !ranked.is_null() {
            #[cfg(feature = "rerank-timing")]
            let old_preedit = out.preedit.clone();
            let r = &*ranked;
            out.preedit = string(r.preedit);
            out.cursor = r.cursor_utf16;
            out.selected = usize::try_from(r.candidate_selected).ok();
            out.active_segment = active_segment(r, &out.preedit, out.selected.is_some());
            out.english_run_utf16_start = r.english_run_utf16_start;
            out.english_run_utf16_len = r.english_run_utf16_len;
            out.candidates = (0..r.candidate_count)
                .map(|i| string(*r.candidates.add(i as usize)))
                .collect();
            out.columns = grid_columns(r);
            out.first = r.candidate_first;
            out.total = r.candidate_total;
            out.prediction = shanjie_windows_is_prediction_row(self.handle) != 0
                || shanjie_windows_is_mixed_hint(self.handle) != 0;
            out.reading_hint = shanjie_windows_is_mixed_hint(self.handle) != 0;
            out.phonetic_pending = shanjie_windows_phonetic_pending(self.handle) != 0;
            shanjie_output_free(ranked);
            self.queue_prediction(out);
            #[cfg(feature = "rerank-timing")]
            {
                return out.preedit != old_preedit;
            }
            #[cfg(not(feature = "rerank-timing"))]
            {
                return false;
            }
        }
        false
    }
    pub(super) fn rerank(&mut self) -> Option<Snapshot> {
        let (finished, _finished_tid) = if let Some(runner) = &self.reranks {
            let (slot, signal) = runner.as_ref();
            let r = slot.lock().unwrap();
            let mut r = signal.wait_while(r, |state| state.busy()).unwrap();
            let latest = r.latest;
            let fin = r.finished.take().filter(|f| f.0 == latest);
            #[cfg(feature = "rerank-timing")]
            let fin_tid = if fin.is_some() {
                r.finished_tid.take()
            } else {
                r.finished_tid = None;
                None
            };
            #[cfg(not(feature = "rerank-timing"))]
            let fin_tid: Option<u64> = None;
            (fin, fin_tid)
        } else {
            (None, None)
        };
        // Only the candidates can change; what the last output committed was already sent.
        let mut out = Snapshot {
            commit: String::new(),
            rerank: false,
            ..self.last.clone()
        };
        if let Some((_, job, 0)) = finished {
            self.rerank_jobs_run = self.rerank_jobs_run.saturating_add(1);
            // SAFETY: the engine and the finished job are live, and `self` is borrowed exclusively.
            let _changed = unsafe { self.apply_rerank(&job, &mut out) };
            #[cfg(feature = "rerank-timing")]
            crate::rerank_timing::record(
                crate::rerank_timing::ROLE_CORE,
                crate::rerank_timing::EV_RESULT_APPLIED,
                0,
                _finished_tid.unwrap_or(0),
                0,
                0,
                _changed as u8,
                crate::rerank_timing::APPLY_CORE_OP_RERANK,
            );
        }
        self.last = out.clone();
        Some(out)
    }
}
