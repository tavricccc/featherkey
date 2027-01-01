mod composition;
mod learning;
mod open;
mod prediction;
mod rerank;
#[cfg(test)]
mod tests;
mod writings;
use shanjie_core::ffi::*;
use std::{
    ffi::{CStr, CString},
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    ptr,
    sync::{Arc, Condvar, Mutex},
    time::Instant,
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0},
        System::Threading::{
            CreateMutexW, GetCurrentThread, ReleaseMutex, SetThreadPriority, WaitForSingleObject,
            THREAD_PRIORITY, THREAD_PRIORITY_NORMAL,
        },
    },
};

use composition::*;
use learning::StoreStamp;
pub(crate) use open::{BuildSource, SharedModel};
use open::ModelStamp;
use rerank::*;
pub use shanjie_shell::protocol::{Failure, Snapshot};

/// Shell bits of `Op::Options` beside the core's Windows options (`shanjie_shell::profile::Document::input_options`).
pub const OPTION_MCBOPOMOFO: u32 = 1 << 26;
pub const OPTION_VERTICAL: u32 = 1 << 27;
pub struct Engine {
    pub handle: *mut ShanjieEngine,
    model: Option<ModelStamp>,
    pub rerank_jobs_run:u64,
    pub last_rerank_ns: Option<u64>,
    /// Set in the resident core: jobs run there instead of before the reply.
    reranks: Option<Runner>,
    predictions: Option<crate::prediction_worker::Runner>,
    prediction_async: bool,
    /// The last output, which `Op::Rerank` reranks.
    last: Snapshot,
    remote: Option<crate::broker::Client>,
    mutex: Option<HANDLE>,
    folder: PathBuf,
    epoch: String,
    learning_stamp: StoreStamp,
    learning_watch: Option<learning::Watch>,
    learning_loaded: bool,
    privacy_allowed: bool,
    replaying: bool,
    failure: Option<Failure>,
    attempt: Vec<(crate::broker::Op, Snapshot)>,
    attempt_cursor: Option<usize>,
}
// The core owns its allocations/mappings and has no thread-affine UI or COM
// objects. Move exclusive ownership only; never share an Engine concurrently.
// The learning mutex is acquired and released within each operation.
unsafe impl Send for Engine {}
impl Default for Engine {
    fn default() -> Self {
        Self {
            handle: ptr::null_mut(),
            model: None,
            rerank_jobs_run:0,
            last_rerank_ns: None,
            reranks: None,
            last: Snapshot::default(),
            remote: None,
            mutex: None,
            folder: PathBuf::new(),
            epoch: String::new(),
            learning_stamp: StoreStamp::default(),
            learning_watch: None,
            learning_loaded: false,
            privacy_allowed: true,
            replaying: false,
            predictions: None,
            prediction_async: false,
            failure: None,
            attempt: Vec::new(),
            attempt_cursor: None,
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        if let Some(runner) = self.reranks.take() {
            // A job still running finishes on its own; nothing applies it.
            runner.0.lock().unwrap().stop = true;
            runner.1.notify_all();
        }
        unsafe {
            shanjie_engine_free(self.handle);
            if let Some(h) = self.mutex {
                let _ = CloseHandle(h);
            }
        }
    }
}
impl Engine {
    pub fn operation(
        &mut self,
        f: impl FnOnce(*mut ShanjieEngine, *mut *mut ShanjieOutput) -> i32,
    ) -> Option<Snapshot> {
        if self.handle.is_null() || !self.begin(250) {
            return None;
        }
        let out = self.invoke(f);
        self.end();
        out
    }
    fn invoke(
        &mut self,
        f: impl FnOnce(*mut ShanjieEngine, *mut *mut ShanjieOutput) -> i32,
    ) -> Option<Snapshot> {
        if self.handle.is_null() {
            return None;
        }
        let mut raw = ptr::null_mut();
        let result = f(self.handle, &mut raw);
        if result != 0 {
            return None;
        }
        unsafe {
            let r = &*raw;
            let string = |p| CStr::from_ptr(p).to_str().unwrap().to_owned();
            let preedit = string(r.preedit);
            let selected = usize::try_from(r.candidate_selected).ok();
            let mut out = Snapshot {
                handled: r.handled != 0,
                commit: string(r.commit),
                cursor: r.cursor_utf16,
                active_segment: active_segment(r, &preedit, selected.is_some()),
                preedit,
                english_run_utf16_start: r.english_run_utf16_start,
                english_run_utf16_len: r.english_run_utf16_len,
                selected,
                columns: grid_columns(r),
                first: r.candidate_first,
                total: r.candidate_total,
                prediction: shanjie_windows_is_prediction_row(self.handle) != 0
                    || shanjie_windows_is_mixed_hint(self.handle) != 0,
                reading_hint: shanjie_windows_is_mixed_hint(self.handle) != 0,
                phonetic_pending: shanjie_windows_phonetic_pending(self.handle) != 0,
                candidates: (0..r.candidate_count)
                    .map(|i| string(*r.candidates.add(i as usize)))
                    .collect(),
                associated: false,
                rerank: false,
                prediction_pending: false,
                learning_unavailable: self.learning_unavailable(),
            };
            shanjie_output_free(raw);
            self.last_rerank_ns = None;
            let mut job=ptr::null_mut();
            let take_rc=shanjie_engine_rerank_take(self.handle,&mut job);
            let job=(take_rc==0&&!job.is_null()).then(||Job(job));
            if let Some(runner)=self.reranks.as_ref() {
                // Only a new decode (new job) or an ended composition/reset invalidates the previous job.
                // Non-decoding keys (e.g. an unfinished syllable) keep an in-flight or finished job valid.
                let mut r=runner.0.lock().unwrap();
                if let Some(job)=job {
                    r.latest+=1;
                    #[cfg(feature = "rerank-timing")]
                    let (tid, replaced_waiting, qlen) = {
                        let tid = crate::rerank_timing::next_job_id();
                        crate::rerank_timing::record(
                            crate::rerank_timing::ROLE_CORE,
                            crate::rerank_timing::EV_JOB_CREATED,
                            0,
                            tid,
                            0,
                            0,
                            0,
                            0,
                        );
                        if let Some(old_fin) = r.finished_tid.take() {
                            crate::rerank_timing::record(
                                crate::rerank_timing::ROLE_CORE,
                                crate::rerank_timing::EV_RESULT_DROPPED,
                                0,
                                old_fin,
                                tid,
                                0,
                                0,
                                crate::rerank_timing::DROP_SUPERSEDED_WAITING,
                            );
                        }
                        let old_wait = r.waiting_tid.replace(tid);
                        if let Some(old_w) = old_wait {
                            crate::rerank_timing::record(
                                crate::rerank_timing::ROLE_CORE,
                                crate::rerank_timing::EV_RESULT_DROPPED,
                                0,
                                old_w,
                                tid,
                                0,
                                0,
                                crate::rerank_timing::DROP_SUPERSEDED_WAITING,
                            );
                        }
                        r.latest_tid = Some(tid);
                        let qlen = (r.running.is_some() as u64) + 1;
                        (tid, old_wait.unwrap_or(0), qlen)
                    };
                    r.finished=None;
                    r.waiting=Some((r.latest,Arc::new(job)));
                    #[cfg(feature = "rerank-timing")]
                    crate::rerank_timing::record(
                        crate::rerank_timing::ROLE_CORE,
                        crate::rerank_timing::EV_JOB_ENQUEUED,
                        0,
                        tid,
                        qlen,
                        replaced_waiting,
                        0,
                        0,
                    );
                    runner.1.notify_all();
                } else if take_rc!=0||out.preedit.is_empty() {
                    #[cfg(feature = "rerank-timing")]
                    {
                        if let Some(old_w) = r.waiting_tid {
                            crate::rerank_timing::record(
                                crate::rerank_timing::ROLE_CORE,
                                crate::rerank_timing::EV_RESULT_DROPPED,
                                0,
                                old_w,
                                0,
                                0,
                                0,
                                crate::rerank_timing::DROP_DISCARDED_RESET,
                            );
                        }
                        if let Some(old_f) = r.finished_tid {
                            crate::rerank_timing::record(
                                crate::rerank_timing::ROLE_CORE,
                                crate::rerank_timing::EV_RESULT_DROPPED,
                                0,
                                old_f,
                                0,
                                0,
                                0,
                                crate::rerank_timing::DROP_DISCARDED_RESET,
                            );
                        }
                    }
                    r.discard();
                    runner.1.notify_all();
                }
                out.rerank=r.pending();
            } else if let Some(job)=job {
                // Tools without a runner rerank before returning; commit is preserved once.
                let started = Instant::now();
                if shanjie_rerank_run(job.0)==0 {
                    self.last_rerank_ns = Some(started.elapsed().as_nanos() as u64);
                    self.rerank_jobs_run=self.rerank_jobs_run.saturating_add(1);
                    self.apply_rerank(&job,&mut out);
                }
            }
            self.queue_prediction(&mut out);
            self.last=out.clone();
            Some(out)
        }
    }
    pub fn key(&mut self, k: ShanjieKey) -> Option<Snapshot> {
        self.key_with_latin(k, None)
    }
    pub fn is_open(&self) -> bool {
        self.remote.is_some() || !self.handle.is_null()
    }
    pub fn key_with_latin(&mut self, k: ShanjieKey, latin: Option<char>) -> Option<Snapshot> {
        self.perform(crate::broker::Op::Key {
            kind: k.kind,
            ch: k.ch,
            modifiers: k.modifiers,
            latin,
        })
    }
    pub fn mixed_pending(&self) -> bool {
        self.remote.as_ref().map_or_else(
            || unsafe { shanjie_windows_is_mixed_pending(self.handle) != 0 },
            |c| c.pending,
        )
    }
    pub fn reset(&mut self, discard: bool) -> Option<Snapshot> {
        // Commit confirms pending Windows selection learning; discard only drops it.
        self.perform(crate::broker::Op::Reset(discard))
    }
    pub fn perform(&mut self, op: crate::broker::Op) -> Option<Snapshot> {
        if let Some(at) = self.attempt_cursor {
            if let Some((old, result)) = self.attempt.get(at) {
                if old != &op {
                    self.failure = Some(Failure::Ambiguous);
                    return None;
                }
                self.attempt_cursor = Some(at + 1);
                return Some(result.clone());
            }
        }
        self.failure = None;
        let mut result = self.perform_uncached(op.clone());
        if result.is_some() {
            if let crate::broker::Op::Privacy(allowed) = &op { self.privacy_allowed = *allowed; }
            if self.remote.is_some() {
                self.last.learning_unavailable = result.as_ref().unwrap().learning_unavailable;
            } else {
                result.as_mut().unwrap().learning_unavailable = self.learning_unavailable();
            }
        }
        if let Some(remote) = self.remote.as_ref() {
            self.failure = remote.failure;
        }
        if result.is_none() && self.failure.is_none() {
            self.failure = Some(Failure::Failed);
        }
        if let (Some(at), Some(snapshot)) = (self.attempt_cursor, result.as_ref()) {
            self.attempt.push((op, snapshot.clone()));
            self.attempt_cursor = Some(at + 1);
        }
        result
    }
    pub fn failure(&self) -> Option<Failure> {
        self.failure
    }
    pub fn learning_unavailable(&self) -> bool {
        if !self.privacy_allowed { return false; }
        if self.remote.is_some() { return self.last.learning_unavailable; }
        let mut flags = 0;
        self.mutex.is_some() && unsafe {
            shanjie_engine_learning_status(self.handle, &mut flags) == 0 && flags & 1 != 0
        }
    }
    pub fn begin_attempt(&mut self) {
        self.attempt_cursor = Some(0);
        self.failure = None;
    }
    pub fn finish_attempt(&mut self, succeeded: bool) {
        self.attempt_cursor = None;
        if succeeded {
            self.attempt.clear();
            self.failure = None;
        }
    }
    pub fn recovery_pending(&self) -> bool {
        !self.attempt.is_empty() || self.failure.is_some_and(|f| f != Failure::Failed)
    }
    pub fn privacy_allowed(&self) -> bool { self.privacy_allowed }
    /// Local maintenance tools only; no snapshot text or learning records leave the engine.
    pub fn benchmark_settings(&self) -> serde_json::Value {
        let s = unsafe { windows_benchmark_settings(&*self.handle) }.expect("semantic model loaded");
        serde_json::json!({"tinylm_sha256":s.tinylm_sha256,"colloquial_enabled":s.colloquial_enabled,
            "cells":s.cells,"header_cells":s.header_cells,"levels":s.levels,"strength":s.strength,"profile":s.profile,
            "finite_fallback":"per-job fallback to header cells remains upstream"})
    }
    pub fn benchmark_idle(&self) -> bool {
        (unsafe { windows_benchmark_idle(&*self.handle) }) && !self.last.rerank && self.last.preedit.is_empty()
    }
    pub fn set_privacy_allowed(&mut self, allowed: bool) -> Option<()> {
        // An unresolved key belongs to the privacy state it started under; its retry must come first.
        if !self.attempt.is_empty() || self.remote.as_ref().is_some_and(|c| c.key_outstanding()) { return Some(()); }
        if allowed != self.privacy_allowed { self.perform(crate::broker::Op::Privacy(allowed))?; }
        Some(())
    }
    fn perform_uncached(&mut self, op: crate::broker::Op) -> Option<Snapshot> {
        if let Some(remote) = self.remote.as_mut() {
            return remote.perform(op);
        }
        use crate::broker::Op;
        let string = |s: String| CString::new(s).ok();
        #[cfg(feature = "rerank-timing")]
        if let Op::Reset(discard) = op {
            crate::rerank_timing::record(
                crate::rerank_timing::ROLE_CORE,
                crate::rerank_timing::EV_ENGINE_RESET,
                0,
                self.current_rerank_job_id().unwrap_or(0),
                0,
                0,
                discard as u8,
                0,
            );
        }
        match op {
            Op::Key {
                kind,
                ch,
                modifiers,
                latin,
            } => {
                // Enter commits the displayed path. Only an explicit Rerank may apply a worker result.
                let cursor = self.last.cursor;
                let mut out = self.operation(|h, o| {
                    // SAFETY: operation supplies a live engine and an exclusive output slot.
                    unsafe { shanjie_windows_key_with_latin(h, ShanjieKey { kind, ch, modifiers }, latin.map_or(0, |c| c as u32), o) }
                })?;
                // Left, Right, Home, End can also navigate candidates. Freeze only a moved caret.
                if matches!(kind, 7 | 8 | 11 | 12) && out.cursor != cursor && out.rerank {
                    if let Some(runner) = &self.reranks {
                        runner.0.lock().unwrap().discard();
                        runner.1.notify_all();
                    }
                    self.last.rerank = false;
                    out.rerank = false;
                }
                Some(out)
            }
            Op::Reset(true) => self.invoke(|h, o| unsafe { shanjie_engine_reset(h, 1, o) }),
            Op::Reset(false) | Op::ShiftMode { .. } => {
                let finish = |h: *mut ShanjieEngine, o: *mut *mut ShanjieOutput| unsafe {
                    if let Op::ShiftMode { to_english } = op {
                        windows_shift_mode(&mut *h, to_english, &mut *o)
                    } else {
                        shanjie_engine_reset(h, 0, o)
                    }
                };
                if self.begin(0) {
                    let out = self.invoke(finish);
                    self.end();
                    out
                } else if self.failure == Some(Failure::Busy) {
                    // Focus loss and mode switches keep working while another process writes learning data.
                    self.failure = None;
                    unsafe { shanjie_engine_set_learning(self.handle, 0); }
                    let out = self.invoke(finish);
                    unsafe { shanjie_engine_set_learning(self.handle, 1); }
                    out
                } else {
                    None
                }
            }
            Op::Pick(index) => self.operation(|h, o| unsafe { shanjie_engine_pick(h, index, o) }),
            Op::Associate(s) => {
                let s = string(s)?;
                self.operation(|h, o| unsafe { shanjie_windows_associate(h, s.as_ptr(), o) })
            }
            Op::Reading => self.operation(|h, o| unsafe { shanjie_windows_reading(h, 1, o) }),
            Op::Prediction(on) => {
                self.operation(|h, o| unsafe { shanjie_engine_set_prediction(h, on as u32, o) })
            }
            Op::Demote(on) => {
                self.operation(|h, o| unsafe { shanjie_engine_set_demote(h, on as u32, o) })
            }
            Op::Punctuation(s) => {
                let s = string(s)?;
                self.operation(|h, o| unsafe { shanjie_windows_punctuation(h, s.as_ptr(), o) })
            }
            Op::Page { forward } => {
                let delta = if forward { 1 } else { -1 };
                self.operation(|h, o| unsafe { shanjie_engine_page(h, delta, o) })
            }
            Op::Space => self.operation(|h, o| unsafe { shanjie_windows_insert_space(h, o) }),
            Op::Context(s) => {
                let s = string(if self.privacy_allowed { s } else { String::new() })?;
                (unsafe { shanjie_engine_set_left_context(self.handle, s.as_ptr()) } == 0)
                    .then(Snapshot::default)
            }
            Op::Privacy(_) if self.handle.is_null() => None,
            Op::Privacy(allowed) => {
                if !allowed {
                    unsafe { windows_pause_learning(&mut *self.handle); }
                    if let Some(runner) = &self.predictions { runner.discard(); }
                    self.last.prediction_pending = false;
                    if let Some(runner) = &self.reranks {
                        let mut r = runner.0.lock().unwrap();
                        #[cfg(feature = "rerank-timing")]
                        {
                            if let Some(old_w) = r.waiting_tid {
                                crate::rerank_timing::record(
                                    crate::rerank_timing::ROLE_CORE,
                                    crate::rerank_timing::EV_RESULT_DROPPED,
                                    0,
                                    old_w,
                                    0,
                                    0,
                                    0,
                                    crate::rerank_timing::DROP_PRIVACY_PAUSED,
                                );
                            }
                            if let Some(old_f) = r.finished_tid {
                                crate::rerank_timing::record(
                                    crate::rerank_timing::ROLE_CORE,
                                    crate::rerank_timing::EV_RESULT_DROPPED,
                                    0,
                                    old_f,
                                    0,
                                    0,
                                    0,
                                    crate::rerank_timing::DROP_PRIVACY_PAUSED,
                                );
                            }
                        }
                        r.discard();
                    }
                } else {
                    self.learning_loaded = false;
                    unsafe { shanjie_engine_set_learning(self.handle, (self.mutex.is_some() && !self.replaying) as u32); }
                }
                self.privacy_allowed = allowed;
                Some(Snapshot::default())
            }
            Op::Options(flags) => {
                // Bits the shell adds beside the core's Windows options: McBopomofo punctuation and the vertical window.
                let windows = flags & !(OPTION_MCBOPOMOFO | OPTION_VERTICAL);
                if unsafe { shanjie_windows_set_input_options(self.handle, windows) } != 0 { return None; }
                self.operation(|h, o| unsafe { shanjie_engine_set_punct_layout(h, (flags & OPTION_MCBOPOMOFO != 0) as u32, o) })?;
                self.operation(|h, o| unsafe { shanjie_engine_set_candidate_vertical(h, (flags & OPTION_VERTICAL != 0) as u32, o) })
                    .map(|_| Snapshot::default())
            }
            // SAFETY: `self.handle` is a live engine handle owned by `self`.
            Op::HalfPunct(mask) => self.operation(|h, o| unsafe { shanjie_engine_set_half_punct(h, mask, o) }).map(|_| Snapshot::default()),
            // SAFETY: `self.handle` is a live engine handle owned by `self`.
            Op::WindowsFullPunct(mask) => { windows_set_full_punct(unsafe { self.handle.as_mut() }?, mask); Some(Snapshot::default()) }
            // SAFETY: `self.handle` is a live engine handle owned by `self`.
            Op::RawPreedit(on) => self.operation(|h, o| unsafe { shanjie_engine_set_english_raw_preedit(h, on as u32, o) }).map(|_| Snapshot::default()),
            Op::Mixed(on) => (unsafe { shanjie_windows_set_mixed_input(self.handle, on as u32) }
                == 0)
                .then(Snapshot::default),
            Op::Tolerance(on) => (unsafe { shanjie_windows_set_mixed_tolerance(self.handle, on as u32) }
                == 0).then(Snapshot::default),
            Op::MixedEnglishWriting(on) => (unsafe { shanjie_windows_set_mixed_english_writing(self.handle, on as u32) }
                == 0).then(Snapshot::default),
            Op::English(on) => (unsafe { shanjie_windows_set_upstream_english(self.handle, on) }
                == 0)
                .then(Snapshot::default),
            Op::PredictionAsync(on) => self.set_prediction_worker(on),
            Op::PredictionNotify(window) => self.set_prediction_notification(window, std::process::id()),
            Op::RerankNotify(window) => self.set_rerank_notification(window, std::process::id()),
            Op::PredictionApply if !self.handle.is_null() => self.apply_prediction(),
            Op::PredictionApply => None,
            Op::Rerank if !self.handle.is_null() => self.rerank(),
            Op::Rerank => None,
        }
    }
    pub fn replay(&mut self, ops: &[crate::broker::Op]) -> bool {
        // Reconstruct only the uncommitted composition after a core restart.
        // Replay must never add the same learning record a second time.
        self.replaying = true;
        unsafe {
            shanjie_engine_set_learning(self.handle, 0);
            shanjie_engine_set_pred_async(self.handle, 0);
        }
        let ok = ops.iter().all(|op| self.perform(op.clone()).is_some());
        self.replaying = false;
        unsafe {
            shanjie_engine_set_learning(self.handle, (self.mutex.is_some() && self.privacy_allowed) as u32);
            shanjie_engine_set_pred_async(self.handle, self.prediction_async as u32);
        }
        self.learning_loaded = false;
        ok
    }
}
impl shanjie_shell::input::Core for Engine {
    fn key(&mut self, key: ShanjieKey) -> Option<Snapshot> {
        Engine::key(self, key)
    }
    fn reset(&mut self, discard: bool) -> Option<Snapshot> {
        Engine::reset(self, discard)
    }
}
