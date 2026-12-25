//! Lost, late and refused replies: input continues, and nothing is committed or learned twice.
use super::*;

pub fn prediction_reply_recovery(data: &Path, restart: bool) {
    use windows::Win32::{
        Foundation::{CloseHandle, WAIT_OBJECT_0},
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    };
    let cfg = Config {
        prediction: true,
        rerank: false,
        learning: false,
        ..Config::default()
    };
    start_fixture(data);
    let mut client = Client::open(data, cfg.clone(), None).unwrap();
    client.perform(Op::PredictionAsync(true)).unwrap();
    let first = client.perform(key('s')).unwrap();
    assert!(first.prediction_pending, "a real prediction job is queued");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !client.prediction_ready() {
        assert!(
            Instant::now() < deadline,
            "prediction worker did not finish"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        client.perform(Op::PredictionApply).is_none(),
        "injected fault loses the result reply"
    );
    if restart {
        let status = control(data, false).unwrap();
        // SAFETY: no pointer is passed; the returned handle is closed below.
        let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, status.pid) }.unwrap();
        control(data, true).unwrap();
        // SAFETY: the process handle is open until it is closed below.
        assert_eq!(unsafe { WaitForSingleObject(process, 5000) }, WAIT_OBJECT_0);
        // SAFETY: the handle was opened above and is closed only here.
        unsafe {
            CloseHandle(process).unwrap();
        }
        // The injection belongs to the retired core. The replacement must answer the replay.
        std::env::remove_var("SHANJIE_TEST_FAULT");
        start_fixture(data);
    }
    for ch in "u3".chars() {
        let answer = client.perform(key(ch));
        assert!(
            answer.is_some(),
            "row-only recovery precedes key={ch}, failure={:?}",
            client.failure
        );
    }
    assert!(client.failure.is_none());
    let commit = client.perform(Op::Reset(false)).unwrap().commit;
    assert_eq!(commit, "你");
    assert_eq!(
        client.perform(Op::Reset(false)).unwrap().commit,
        "",
        "prediction completion never commits twice"
    );
    let mut reference = Client::open(data, cfg, None).unwrap();
    for ch in "su3".chars() {
        reference.perform(key(ch)).unwrap();
    }
    assert_eq!(reference.perform(Op::Reset(false)).unwrap().commit, commit);
    println!("PASS prediction reply recovery restart={restart}: lost/delayed row completion, replay, next key and exactly-once commit");
}

/// An unanswered privacy change is idempotent: it must never strand the next key, even across a restart.
pub fn privacy_lost(data: &Path) {
    let mut client = Client::open(data, config(false), None).unwrap();
    client.perform(Op::Tolerance(false)).unwrap();
    for ch in "su3".chars() {
        client.perform(key(ch)).unwrap();
    }
    assert!(
        client.perform(Op::Privacy(false)).is_none(),
        "the fault must lose this reply"
    );
    if std::env::var("SHANJIE_TEST_FAULT").as_deref() == Ok("before-apply") {
        let _ = control(data, true);
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut typed = false;
    for _ in 0..20 {
        if client.perform(key('c')).is_some() {
            typed = true;
            break;
        }
        assert_ne!(client.failure, Some(Failure::Ambiguous));
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(typed);
    for ch in "l3".chars() {
        client.perform(key(ch)).unwrap();
    }
    assert_eq!(client.perform(Op::Reset(false)).unwrap().commit, "你好");
    println!("PASS unanswered privacy change completes before the next key");
}
pub fn request_fault(data: &Path) {
    let mode = std::env::var("SHANJIE_TEST_FAULT").unwrap();
    let mut client = Client::open(data, config(false), None).unwrap();
    assert!(client.perform(Op::Mixed(true)).is_some());
    for ch in "adb".chars() {
        assert!(client.perform(key(ch)).is_some());
    }
    let enter = Op::Key {
        kind: 3,
        ch: 0,
        modifiers: 0,
        latin: None,
    };
    assert!(client.perform(enter.clone()).is_none());
    let result = client
        .perform(enter)
        .expect("same request resumes its cached or pending result");
    assert_eq!(result.commit, "adb");
    assert!(result.preedit.is_empty());
    assert_eq!(client.perform(Op::Reset(false)).unwrap().commit, "");
    println!("PASS {mode}: sequence result acknowledged once");
}
/// A rerank whose reply was lost or late must not stop the next key: it is completed first, under its own sequence.
pub fn rerank_lost(data: &Path) {
    let mode = std::env::var("SHANJIE_TEST_FAULT").unwrap();
    let typed = |client: &mut Client, keys: &str| {
        for ch in keys.chars() {
            assert!(client.perform(key(ch)).is_some());
        }
    };
    let mut client = Client::open(data, config(false), None).unwrap();
    typed(&mut client, "su3");
    assert!(
        client.perform(Op::Rerank).is_none(),
        "the fault must lose this reply"
    );
    assert_ne!(client.failure, Some(Failure::Ambiguous));
    typed(&mut client, "cl3");
    let commit = client.perform(Op::Reset(false)).unwrap().commit;
    assert!(client.failure.is_none());
    assert_eq!(
        client.perform(Op::Reset(false)).unwrap().commit,
        "",
        "committed once"
    );
    let mut control = Client::open(data, config(false), None).unwrap();
    typed(&mut control, "su3");
    control.perform(Op::Rerank).unwrap();
    typed(&mut control, "cl3");
    assert_eq!(commit, control.perform(Op::Reset(false)).unwrap().commit);
    println!("PASS {mode}: unanswered rerank completes before the next key, commit once");
}
/// When the core restarted, nobody can say whether the rerank ran: keep the guard, and a new session types normally.
pub fn rerank_unknown(data: &Path) {
    let mut client = Client::open(data, config(false), None).unwrap();
    for ch in "su3".chars() {
        assert!(client.perform(key(ch)).is_some());
    }
    assert!(
        client.perform(Op::Rerank).is_none(),
        "the fault must lose this reply"
    );
    control(data, true).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    for _ in 0..5 {
        assert!(client.perform(key('c')).is_none());
        if client.failure == Some(Failure::Ambiguous) {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(client.failure, Some(Failure::Ambiguous));
    let mut fresh = Client::open(data, config(false), None).unwrap();
    for ch in "su3".chars() {
        assert!(fresh.perform(key(ch)).is_some());
    }
    assert_eq!(fresh.perform(Op::Reset(false)).unwrap().commit, "你");
    println!("PASS rerank with an unknown result stays ambiguous; a new session recovers input");
}
/// Only a rerank is completed for the next operation; any other unanswered operation still blocks a different one.
pub fn outstanding_other(data: &Path) {
    let mut client = Client::open(data, config(false), None).unwrap();
    assert!(client.perform(Op::Mixed(true)).is_some());
    for ch in "adb".chars() {
        assert!(client.perform(key(ch)).is_some());
    }
    let enter = Op::Key {
        kind: 3,
        ch: 0,
        modifiers: 0,
        latin: None,
    };
    assert!(
        client.perform(enter).is_none(),
        "the fault must lose this reply"
    );
    assert!(client.perform(key('x')).is_none());
    assert_eq!(client.failure, Some(Failure::Ambiguous));
    println!("PASS a different unanswered operation stays guarded");
}
pub fn busy_learning(data: &Path) {
    use windows::{
        core::PCWSTR,
        Win32::{Foundation::*, System::Threading::*},
    };
    let mut client = Client::open(data, config(true), None).unwrap();
    client.perform(Op::Mixed(true)).unwrap();
    let folder = crate::profile::folder();
    let name = crate::wide(&format!(
        "Local\\ShanjieLearning-{}",
        folder.to_str().unwrap().to_uppercase().replace('\\', "_")
    ));
    // SAFETY: the name is a live, null-terminated buffer.
    let mutex = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())).unwrap() };
    // SAFETY: the mutex handle is open until it is closed below.
    assert_eq!(unsafe { WaitForSingleObject(mutex, 1000) }, WAIT_OBJECT_0);
    assert!(client.perform(key('a')).is_none());
    assert_eq!(client.failure, Some(Failure::Busy));
    // SAFETY: this thread acquired the mutex above, and the handle is closed only here.
    unsafe {
        ReleaseMutex(mutex).unwrap();
        CloseHandle(mutex).unwrap();
    }
    assert_eq!(client.perform(key('a')).unwrap().preedit, "a");
    assert_eq!(client.perform(Op::Reset(false)).unwrap().commit, "a");
    println!("PASS learning contention preserves request order");
}
pub fn ambiguous(data: &Path) {
    let mut client = Client::open(data, config(true), None).unwrap();
    client.perform(Op::Context("他們".into())).unwrap();
    client.perform(Op::Mixed(true)).unwrap();
    let mut original = Snapshot::default();
    for ch in "su3".chars() {
        original = client.perform(key(ch)).unwrap();
    }
    let candidates = client
        .perform(Op::Key {
            kind: 10,
            ch: 0,
            modifiers: 0,
            latin: None,
        })
        .unwrap();
    let index = candidates
        .candidates
        .iter()
        .position(|word| {
            word != &original.preedit
                && word
                    .chars()
                    .all(|ch| ('\u{3400}'..='\u{9fff}').contains(&ch))
        })
        .unwrap();
    client.perform(Op::Pick(index as u32)).unwrap();
    let enter = Op::Key {
        kind: 3,
        ch: 0,
        modifiers: 0,
        latin: None,
    };
    assert!(client.perform(enter.clone()).is_none());
    let file = crate::profile::folder().join("learning.tsv");
    let before = std::fs::read(&file).unwrap();
    control(data, true).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    for _ in 0..5 {
        assert!(client.perform(enter.clone()).is_none());
        if client.failure == Some(Failure::Ambiguous) {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(client.failure, Some(Failure::Ambiguous));
    assert_eq!(std::fs::read(file).unwrap(), before);
    println!(
        "PASS lost result followed by restart is retained, never blindly replayed or learned twice"
    );
}
pub fn capacity(data: &Path) {
    let mut clients = Vec::new();
    for _ in 0..64 {
        clients.push(Client::open(data, config(false), None).expect("slot available"));
    }
    assert!(Client::open(data, config(false), None).is_none());
    assert!(clients[0].perform(Op::Mixed(true)).is_some());
    assert_eq!(clients[0].perform(key('a')).unwrap().preedit, "a");
    clients.pop();
    std::thread::sleep(Duration::from_millis(550));
    let mut replacement =
        Client::open(data, config(false), None).expect("released slot accepts replacement");
    assert!(replacement.perform(Op::Mixed(true)).is_some());
    assert_eq!(replacement.perform(key('b')).unwrap().preedit, "b");
    println!("PASS 64 sessions, excess refusal, existing-session liveness and capacity recovery");
}

pub fn restart(data: &Path) {
    let mut client = Client::open(data, config(false), None).unwrap();
    client.perform(Op::Mixed(true)).unwrap();
    for ch in "ad".chars() {
        client.perform(key(ch)).unwrap();
    }
    control(data, true).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert!(client.perform(key('b')).is_none());
    let mut result = None;
    for _ in 0..4 {
        result = client.perform(key('b'));
        if result.is_some() {
            break;
        }
        assert_ne!(client.failure, Some(Failure::Ambiguous));
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(result.unwrap().preedit, "adb");
    assert_eq!(client.perform(Op::Reset(false)).unwrap().commit, "adb");
    println!("PASS restart reconstructs only acknowledged uncommitted input");
}
