use super::*;

#[test]
fn closed_engine_has_no_privacy_operation_until_it_has_a_core_owner() {
    let mut engine = Engine::default();
    assert!(engine.set_privacy_allowed(false).is_none());
    assert!(!engine.is_open());
}

#[test]
fn composition_highlight_stays_inside_an_active_composition() {
    let editing = |text, cursor, start, len| composition_highlight(text, cursor, start, len, false);
    assert_eq!(editing("", 0, 0, 1), None);
    assert_eq!(editing("", 3, 0, 1), None);
    assert_eq!(
        editing("你", 1, 0, 1),
        None,
        "the caret at the end is still typing"
    );
    assert_eq!(editing("8你", 2, 0, 2), None);
    assert_eq!(editing("8你", 0, 0, 2), Some([0, 1]));
    assert_eq!(editing("8你", 1, 0, 2), Some([1, 2]));
    assert_eq!(editing("你", 0, 0, 1), Some([0, 1]));
    assert_eq!(
        editing("該修的", 0, 0, 3),
        Some([0, 1]),
        "a span of the whole composition is one character at the caret"
    );
    assert_eq!(editing("該修的", 1, 0, 2), Some([0, 2]));
    assert_eq!(
        editing("你你你你", 3, 2, 1),
        Some([2, 3]),
        "the word before the caret stays marked"
    );
    assert_eq!(composition_highlight("日月", 0, 0, 2, true), Some([0, 2]));
    assert_eq!(composition_highlight("日月", 2, 1, 1, true), Some([1, 2]));
}
#[test]
fn discarded_rerank_leaves_the_current_output_available() {
    let mut engine = Engine::default();
    engine.last = Snapshot {
        preedit: "原組字".into(),
        rerank: true,
        ..Default::default()
    };
    let runner = Arc::new((
        Mutex::new(Reranks {
            latest: 1,
            running: Some(1),
            ..Default::default()
        }),
        Condvar::new(),
    ));
    engine.reranks = Some(runner.clone());
    runner.0.lock().unwrap().discard();
    let output = engine.rerank().unwrap();
    assert!(!output.rerank);
    assert_eq!(output.preedit, "原組字");
}

#[test]
fn reranks_pending_and_discard_track_inflight_and_finished_states() {
    let mut state = Reranks {
        latest: 1,
        running: Some(1),
        ..Default::default()
    };
    assert!(state.busy());
    assert!(state.pending());
    state.running = None;
    assert!(!state.busy());
    assert!(!state.pending());

    state.running = Some(1);
    state.discard();
    assert_eq!(state.latest, 2);
    assert!(!state.busy());
    assert!(!state.pending());
}

#[test]
fn rerank_worker_uses_normal_priority_without_altering_process_or_other_threads() {
    use std::sync::mpsc;
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetPriorityClass, GetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };

    assert_eq!(DEFAULT_RERANK_WORKER_PRIORITY, THREAD_PRIORITY_NORMAL);
    assert_eq!(DEFAULT_RERANK_WORKER_PRIORITY.0, 0);

    // The test runner can choose its own process and thread priorities.
    // SAFETY: the pseudo handle always names this process.
    let process_class_before = unsafe { GetPriorityClass(GetCurrentProcess()) };
    // SAFETY: the pseudo handle always names the calling thread.
    let caller_prio_before = unsafe { GetThreadPriority(GetCurrentThread()) };

    let (peer_ready_tx, peer_ready_rx) = mpsc::channel();
    let (peer_go_tx, peer_go_rx) = mpsc::channel();
    let peer = std::thread::Builder::new()
        .name("Shanjie peer priority check".into())
        .spawn(move || {
            // SAFETY: the pseudo handle always names the calling thread.
            let before = unsafe { GetThreadPriority(GetCurrentThread()) };
            peer_ready_tx.send(before).unwrap();
            peer_go_rx.recv().unwrap();
            // SAFETY: the pseudo handle always names the calling thread.
            unsafe { GetThreadPriority(GetCurrentThread()) }
        })
        .unwrap();
    let peer_prio_before = peer_ready_rx.recv().unwrap();

    let runner: Runner = Arc::new((
        Mutex::new(Reranks {
            stop: true,
            ..Default::default()
        }),
        Condvar::new(),
    ));
    let worker = runner.clone();
    let worker_handle = std::thread::Builder::new()
        .name("Shanjie rerank".into())
        .spawn(move || {
            // SAFETY: the pseudo handle always names the calling thread.
            unsafe {
                SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL).unwrap();
                assert_eq!(
                    GetThreadPriority(GetCurrentThread()),
                    THREAD_PRIORITY_BELOW_NORMAL.0
                );
            }
            rerank_worker(worker);
            // SAFETY: the pseudo handle always names the calling thread.
            unsafe { GetThreadPriority(GetCurrentThread()) }
        })
        .unwrap();

    let worker_prio_after = worker_handle.join().unwrap();
    assert_eq!(worker_prio_after, THREAD_PRIORITY_NORMAL.0);

    peer_go_tx.send(()).unwrap();
    assert_eq!(peer.join().unwrap(), peer_prio_before);
    assert_eq!(
        // SAFETY: the pseudo handle always names this process.
        unsafe { GetPriorityClass(GetCurrentProcess()) },
        process_class_before
    );
    assert_eq!(
        // SAFETY: the pseudo handle always names the calling thread.
        unsafe { GetThreadPriority(GetCurrentThread()) },
        caller_prio_before
    );
}

#[test]
fn rerank_in_background_spawns_single_runner_and_stops_on_drop() {
    let mut engine = Engine::default();
    engine.rerank_in_background();
    let runner = engine.reranks.clone().expect("rerank runner should spawn");
    assert!(engine.rerank_ready());
    assert!(!runner.0.lock().unwrap().stop);
    drop(engine);
    assert!(runner.0.lock().unwrap().stop);
}
