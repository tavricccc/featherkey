// Only immutable lexicon/model resources are shared. Composition and learning
// policy stay in each Engine, so two clients cannot see each other's text.
// Caches hold weak references to live engines' immutable arcs so shared cores,
// models and active pack layers are reused while retired sessions release memory.
use std::sync::{Mutex, OnceLock, Weak};
static WINDOWS_LEX_LOADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static WINDOWS_MODEL_LOADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
// Unit tests run in parallel threads: count this thread's loads too, so another
// test's cache miss cannot leak into an exact reuse assertion.
#[cfg(test)]
thread_local! { static THREAD_LOADS: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) }; }
fn count_windows_load(model: bool) {
    let counter = if model { &WINDOWS_MODEL_LOADS } else { &WINDOWS_LEX_LOADS };
    counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    THREAD_LOADS.with(|loads| {
        let (lex, lm) = loads.get();
        loads.set(if model { (lex, lm + 1) } else { (lex + 1, lm) });
    });
}
/// (lexicon, model) loads made by the current thread.
#[cfg(test)]
fn thread_loads() -> (u64, u64) {
    THREAD_LOADS.with(std::cell::Cell::get)
}

pub struct WindowsBenchmarkSettings {
    pub tinylm_sha256: String,
    pub colloquial_enabled: bool,
    pub cells: [(f64, f64, f64); 3],
    pub header_cells: [(f64, f64, f64); 3],
    pub levels: u32,
    pub strength: &'static str,
    pub profile: &'static str,
}
impl Engine {
    // Read the very same pairing decision and cells used when creating a job.
    pub fn windows_benchmark_settings(&self) -> Option<WindowsBenchmarkSettings> {
        let model = self.tinylm.as_ref()?;
        let colloquial = self.colloquial.is_some() && colloquial::applies(self.profile, model);
        let levels = [RerankLevel::Conservative, RerankLevel::Standard, RerankLevel::Aggressive];
        let cells = levels
            .map(|level| if colloquial { colloquial::cell(level) } else { model.params(self.profile, level) });
        Some(WindowsBenchmarkSettings {
            tinylm_sha256: model.file_sha256().to_owned(), colloquial_enabled: colloquial, cells,
            header_cells: levels.map(|level| model.params(self.profile, level)), levels: self.rerank_levels(),
            strength: match self.rerank_level { RerankLevel::Conservative=>"conservative",RerankLevel::Standard=>"standard",RerankLevel::Aggressive=>"aggressive" },
            profile: if self.profile==Profile::Chat {"chat"}else{"formal"},
        })
    }

    pub fn windows_benchmark_idle(&self) -> bool {
        self.syls.is_empty() && self.pend.iter().all(Option::is_none) && self.run.is_empty()
            && self.mixed_raw.is_empty() && self.pending_literal.is_empty() && self.drun.is_none()
            && self.cands.is_none() && self.pred.is_empty() && self.fixed.is_empty()
            && self.left.is_empty() && self.left_full.is_empty() && !self.left_cut && !self.left_fresh && self.recur.len() == 0
            && self.rerank_job.is_none() && self.learner.records().is_empty()
            && self.windows_learning_prefix.is_none()
    }
}

#[cfg(test)]
mod windows_pack_cache_tests {
    use super::*;

    #[test]
    fn personal_and_cached_lexicons_keep_pack_layer_and_release_when_dropped() {
        let dir = std::env::temp_dir().join(format!("shanjie-pack-cache-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(dir.join("packs")).unwrap();
        std::fs::write(dir.join("mcbpmf-data.txt"), "ㄋㄧˇ 你 -1\nㄓˊ 值 -1\n").unwrap();
        for name in ["overlay-add.tsv", "sandhi-add.tsv", "names-add.tsv", "demote.tsv", "variant-order.tsv", "rerank-protect.tsv", "std-exempt.tsv"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        std::fs::write(dir.join("packs/acg-add.tsv"), "ㄇㄠ-ㄆㄠ-ㄇㄠ\t貓泡貓\t-7\tacg-oov\n").unwrap();
        std::fs::write(dir.join("packs/beauty-add.tsv"), "ㄇㄠ\t貓\t-7\tbeauty\n").unwrap();
        std::fs::write(dir.join("packs/it-add.tsv"), "ㄉㄧㄢˋ-ㄋㄠˇ\t電腦\t-7\tit\n").unwrap();
        std::fs::write(dir.join("packs/quotes-add.tsv"), "ㄋㄧˇ-ㄏㄠˇ\t你好\t-7\tquotes\n").unwrap();
        std::fs::write(dir.join("english-next.tsv"), "E\trust\t10\nW\trust\t值\t1\n").unwrap();
        std::fs::write(dir.join("mixed-words.tsv"), "cp\tㄓˊ\tCP值\t100\n").unwrap();
        std::fs::write(dir.join("english.tsv"), "T\t1000\nN\t40\nA\t10\nE\tspeech\t10\n").unwrap();
        std::fs::write(dir.join(WORD_BOOST_FILE), "值\tㄓˊ\tbase\tcache fixture\n").unwrap();
        let personal = dir.join("personal.tsv");
        std::fs::write(&personal, "ㄋㄧˇ 妳 -2\nㄇㄠ-ㄆㄠ-ㄇㄠ 貓泡貓 -1\n").unwrap();
        for personal in [None, Some(personal.as_path())] {
            let anchor = Engine::new_with_personal(&dir, Layout::Standard, personal, 0).unwrap();
            let weak_core = anchor.lex.windows_weak_core();
            let weak_boost = Arc::downgrade(anchor.word_boost.as_ref().unwrap());
            for packs in [PACK_ACG, PACK_ACG | PACK_BEAUTY] {
                let first = Engine::new_with_personal(&dir, Layout::Standard, personal, packs).unwrap();
                let mut cached = Engine::new_with_personal(&dir, Layout::Standard, personal, packs).unwrap();
                assert!(first.lex.same_core(&anchor.lex));
                assert!(Arc::ptr_eq(&first.lex, &cached.lex));
                assert!(first.lex.layer_stats().0 > 0);
                assert_eq!(cached.lex.layer_has_single(), packs & PACK_BEAUTY != 0);
                assert!(Arc::ptr_eq(first.en_table.as_ref().unwrap(), cached.en_table.as_ref().unwrap()));
                assert!(Arc::ptr_eq(first.mixed.as_ref().unwrap(), cached.mixed.as_ref().unwrap()));
                assert!(Arc::ptr_eq(first.auto_table.as_ref().unwrap(), cached.auto_table.as_ref().unwrap()));
                assert!(Arc::ptr_eq(anchor.word_boost.as_ref().unwrap(), cached.word_boost.as_ref().unwrap()));
                let expected_score = if personal.is_some() { -1.0 } else { -7.0 };
                let entries = cached.lex.entries(&["ㄇㄠ".into(), "ㄆㄠ".into(), "ㄇㄠ".into()]);
                assert_eq!(entries, [("貓泡貓", expected_score)]);
                assert!(cached.lex.is_overlay_only("貓泡貓"));
                cached.set_key_scheme(1).unwrap();
                cached.set_prediction(false).unwrap();
                cached.set_english(true).unwrap();
                for pick in [0, 1] {
                    for key in [Key::ch('c', MOD_SHIFT), Key::ch('p', 0), Key::new(KeyKind::Space), Key::ch('5', 0), Key::ch('6', 0)] {
                        cached.key(key).unwrap();
                    }
                    let list = cached.key(Key::new(KeyKind::Down)).unwrap();
                    assert_eq!(list.candidates[0], "CP值");
                    // The window opens on the current word; the mixed word spans the English token, which has no reading.
                    assert_eq!(cached.candidate_reading(), "ㄓˊ");
                    let sel = std::mem::replace(&mut cached.cands.as_mut().unwrap().sel, 0);
                    assert!(cached.candidate_reading().is_empty());
                    cached.cands.as_mut().unwrap().sel = sel;
                    let selected = cached.pick(pick).unwrap().unwrap();
                    assert_eq!(selected.preedit, if pick == 0 { "CP值" } else { "Cp值" });
                    cached.reset(ResetMode::Discard);
                }
            }
            // 12 consecutive pack switches keep sharing the core and drop retired layers.
            let mut current = anchor;
            let mut retired_lexes = Vec::new();
            let loads_before = thread_loads().0;
            for mask in [PACK_ACG, PACK_BEAUTY, PACK_IT, PACK_QUOTES, PACK_ACG | PACK_IT, PACK_BEAUTY | PACK_QUOTES, 0, PACK_ACG | PACK_BEAUTY, PACK_IT | PACK_QUOTES, PACK_ACG, PACK_BEAUTY, PACK_ALL] {
                let next = Engine::new_with_personal(&dir, Layout::Standard, personal, mask).unwrap();
                assert!(next.lex.same_core(&current.lex));
                retired_lexes.push(Arc::downgrade(&current.lex));
                current = next;
            }
            assert_eq!(thread_loads().0, loads_before);
            assert!(retired_lexes.iter().all(|w| w.upgrade().is_none() || w.upgrade().is_some_and(|l| Arc::ptr_eq(&l, &current.lex))));
            drop(current);
            assert!(weak_core.upgrade().is_none(), "core releases once all engines drop");
            assert!(weak_boost.upgrade().is_none(), "checked boost table releases with its last engine");
        }
        let old = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        std::fs::write(dir.join(WORD_BOOST_FILE), "invalid boost row\n").unwrap();
        assert!(Engine::new_with_personal(&dir, Layout::Standard, None, 0).is_err(), "an existing cached engine must not hide a changed bad table");
        std::fs::write(dir.join(WORD_BOOST_FILE), "值\tㄓˊ\tbase\tupdated cache fixture\n").unwrap();
        let updated = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        assert!(!Arc::ptr_eq(old.word_boost.as_ref().unwrap(), updated.word_boost.as_ref().unwrap()));
        drop((old, updated));
        std::fs::write(dir.join("english.tsv"), "bad auto table\n").unwrap();
        for personal in [None, Some(personal.as_path())] {
            assert!(Engine::new_with_personal(&dir, Layout::Standard, personal, PACK_ACG).unwrap().auto_table.is_none());
        }
        std::fs::write(dir.join("english-next.tsv"), "invalid table\n").unwrap();
        assert!(Engine::new_with_personal(&dir, Layout::Standard, None, PACK_ACG).is_err());
        assert!(Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), PACK_ACG).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Writes `raw` with a paired classes.sjc beside it (K 0: only <s> and </s> have a class), as upstream's loader requires.
    fn write_model(path: &std::path::Path, raw: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, raw).unwrap();
        let classes = crate::lm::test_classes(raw, 0, 0.8, &[1, 2, 0xFFFF, 0xFFFF, 0xFFFF], &[1.0, 1.0, 0.0, 0.0, 0.0], &[0.1; 9]);
        std::fs::write(path.with_file_name("classes.sjc"), classes).unwrap();
    }
    fn synthetic_sjlm(ni_count: u32, nu_count: u32) -> Vec<u8> {
        // Vocab strictly UTF-8 sorted after <s>, </s>: 你 (E4 BD A0) < 好 (E5 A5 BD) < 妳 (E5 A6 B3).
        let mut b = b"SJLM0001".to_vec();
        let total = u64::from(ni_count) + u64::from(nu_count);
        b.extend(5u32.to_le_bytes());
        b.extend((total * 2).to_le_bytes());
        b.extend(total.to_le_bytes());
        b.extend(0.75f64.to_le_bytes());
        for w in ["<s>", "</s>", "你", "好", "妳"] {
            b.extend((w.len() as u16).to_le_bytes());
            b.extend(w.as_bytes());
        }
        for u in [0u64, 0, u64::from(ni_count), total, u64::from(nu_count)] {
            b.extend(u.to_le_bytes());
        }
        b.extend(3u32.to_le_bytes());
        for ctx in [0u32, 2, 4] {
            b.extend(ctx.to_le_bytes());
        }
        for t in [total, u64::from(ni_count), u64::from(nu_count)] {
            b.extend(t.to_le_bytes());
        }
        for off in [0u32, 2, 3, 4] {
            b.extend(off.to_le_bytes());
        }
        b.extend(4u32.to_le_bytes());
        for nxt in [2u32, 4, 3, 3] {
            b.extend(nxt.to_le_bytes());
        }
        for cnt in [ni_count, nu_count, ni_count, nu_count] {
            b.extend(cnt.to_le_bytes());
        }
        b
    }

    fn decode_nihao(engine: &mut Engine) -> String {
        engine.reset(ResetMode::Discard);
        let mut last = String::new();
        for ch in ['s', 'u', '3', 'c', 'l', '3'] {
            last = engine.key(Key::ch(ch, 0)).unwrap().preedit;
        }
        engine.reset(ResetMode::Discard);
        last
    }

    #[test]
    fn dual_models_share_lexicon_core_but_isolate_lm_caches_and_release_weak_refs() {
        let dir = std::env::temp_dir().join(format!(
            "shanjie-dual-model-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(dir.join("packs")).unwrap();
        std::fs::create_dir_all(dir.join("models/a")).unwrap();
        std::fs::create_dir_all(dir.join("models/b")).unwrap();
        std::fs::write(dir.join("mcbpmf-data.txt"), "ㄋㄧˇ 你 -2\nㄋㄧˇ 妳 -2\nㄏㄠˇ 好 -1\n").unwrap();
        for name in ["overlay-add.tsv", "sandhi-add.tsv", "names-add.tsv", "demote.tsv", "variant-order.tsv", "rerank-protect.tsv", "std-exempt.tsv"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        std::fs::write(dir.join("packs/acg-add.tsv"), "ㄇㄠ-ㄆㄠ-ㄇㄠ\t貓泡貓\t-7\tacg-oov\n").unwrap();
        std::fs::write(dir.join("packs/beauty-add.tsv"), "ㄇㄠ\t貓\t-7\tbeauty\n").unwrap();
        let boost_path = dir.join(WORD_BOOST_FILE);
        std::fs::write(&boost_path, "好\tㄏㄠˇ\tbase\tversion 1\n").unwrap();

        let raw_a = synthetic_sjlm(100, 1);
        let raw_b = synthetic_sjlm(1, 100);
        let map_a = dir.join("models/a/bigram.sjlm");
        let map_b = dir.join("models/b/bigram.sjlm");
        write_model(&map_a, &raw_a);
        write_model(&map_b, &raw_b);

        let loads_start = thread_loads().1;
        let mut eng_a = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        eng_a.load_lm(&map_a).unwrap();
        assert_eq!(thread_loads().1, loads_start + 1);

        let mut eng_b = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        eng_b.load_lm(&map_b).unwrap();
        assert_eq!(thread_loads().1, loads_start + 2);

        // Both engines share the lexicon core/layer, while LM and CappedCore/CappedLexicon stay isolated.
        assert!(Arc::ptr_eq(&eng_a.lex, &eng_b.lex));
        let st_a = eng_a.lm.as_ref().unwrap();
        let st_b = eng_b.lm.as_ref().unwrap();
        assert!(!Arc::ptr_eq(&st_a.lm, &st_b.lm));
        assert!(!Arc::ptr_eq(&st_a.capped, &st_b.capped));
        assert!(!Arc::ptr_eq(st_a.capped.core(), st_b.capped.core()));
        assert_ne!(st_a.lm.sha256(), st_b.lm.sha256());
        let sha_b = st_b.lm.sha256().to_owned();
        let weak_a_lm = Arc::downgrade(&st_a.lm);
        let weak_b_lm = Arc::downgrade(&st_b.lm);
        let weak_b_core = Arc::downgrade(st_b.capped.core());
        assert_eq!(decode_nihao(&mut eng_a), "你好");
        assert_eq!(decode_nihao(&mut eng_b), "妳好");

        // Same-model concurrent sessions hit SESSION_MODEL_CACHE (same pack) and LM_CACHE/CAPPED_CORE_CACHE (diff pack).
        let mut eng_b_same = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        eng_b_same.load_lm(&map_b).unwrap();
        let mut eng_b_diff_pack = Engine::new_with_personal(&dir, Layout::Standard, None, PACK_ACG).unwrap();
        eng_b_diff_pack.load_lm(&map_b).unwrap();
        assert_eq!(thread_loads().1, loads_start + 2);
        assert!(Arc::ptr_eq(&eng_b.lm.as_ref().unwrap().lm, &eng_b_same.lm.as_ref().unwrap().lm));
        assert!(Arc::ptr_eq(&eng_b.lm.as_ref().unwrap().capped, &eng_b_same.lm.as_ref().unwrap().capped));
        assert!(eng_b_diff_pack.lex.same_core(&eng_a.lex));
        assert!(Arc::ptr_eq(&eng_b.lm.as_ref().unwrap().lm, &eng_b_diff_pack.lm.as_ref().unwrap().lm));
        assert!(Arc::ptr_eq(eng_b.lm.as_ref().unwrap().capped.core(), eng_b_diff_pack.lm.as_ref().unwrap().capped.core()));
        assert!(!Arc::ptr_eq(&eng_a.lm.as_ref().unwrap().lm, &eng_b_diff_pack.lm.as_ref().unwrap().lm));
        assert_eq!(decode_nihao(&mut eng_b_same), "妳好");
        assert_eq!(decode_nihao(&mut eng_b_diff_pack), "妳好");

        // Shared reuse succeeds for matching model across pack switch, and refuses a mismatched model path.
        let shared_a = eng_a.share().unwrap();
        let shared_b = eng_b.share().unwrap();
        assert!(Engine::new_with_personal_shared(&shared_a, &map_b, Layout::Standard, None, PACK_ACG).is_err());
        let mut eng_b_shared = Engine::new_with_personal_shared(&shared_b, &map_b, Layout::Standard, None, PACK_ACG | PACK_BEAUTY).unwrap();
        assert_eq!(thread_loads().1, loads_start + 2);
        assert!(Arc::ptr_eq(&eng_b.lm.as_ref().unwrap().lm, &eng_b_shared.lm.as_ref().unwrap().lm));
        assert!(Arc::ptr_eq(eng_b.lm.as_ref().unwrap().capped.core(), eng_b_shared.lm.as_ref().unwrap().capped.core()));
        assert_eq!(decode_nihao(&mut eng_b_shared), "妳好");

        // Dropping every engine/shared of model B releases its weak cache entries while model A stays alive.
        drop((eng_b, eng_b_same, eng_b_diff_pack, eng_b_shared, shared_b, shared_a));
        assert!(weak_b_lm.upgrade().is_none(), "model B Lm must release once its engines drop");
        assert!(weak_b_core.upgrade().is_none(), "model B CappedCore must release once its engines drop");
        assert!(weak_a_lm.upgrade().is_some(), "model A Lm stays alive while eng_a is open");
        assert_eq!(decode_nihao(&mut eng_a), "你好");

        // Reopening model B reloads it cleanly and keeps both models isolated.
        let mut eng_b_reopen = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        eng_b_reopen.load_lm(&map_b).unwrap();
        assert_eq!(thread_loads().1, loads_start + 3);
        assert_eq!(eng_b_reopen.lm.as_ref().unwrap().lm.sha256(), sha_b);
        assert_eq!(decode_nihao(&mut eng_b_reopen), "妳好");
        assert_eq!(decode_nihao(&mut eng_a), "你好");

        // A same-sized edit that preserves mtime must refresh the capped table
        // while still sharing the unchanged lexicon and mapped model.
        let before = std::fs::metadata(&boost_path).unwrap();
        let old_tag = eng_a.word_boost_tag();
        let replacement = "好\tㄏㄠˇ\tbase\tversion 2\n";
        std::fs::write(&boost_path, replacement).unwrap();
        std::fs::File::options().write(true).open(&boost_path).unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(before.modified().unwrap())).unwrap();
        let after = std::fs::metadata(&boost_path).unwrap();
        assert_eq!((after.len(), after.modified().unwrap()), (before.len(), before.modified().unwrap()));
        let mut updated = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        updated.load_lm(&map_a).unwrap();
        let old_state = eng_a.lm.as_ref().unwrap();
        let updated_state = updated.lm.as_ref().unwrap();
        assert!(Arc::ptr_eq(&eng_a.lex, &updated.lex));
        assert!(Arc::ptr_eq(&old_state.lm, &updated_state.lm));
        assert!(!Arc::ptr_eq(&old_state.capped, &updated_state.capped));
        assert_eq!(thread_loads().1, loads_start + 3);
        assert!(!old_tag.is_empty());
        assert_eq!(eng_a.word_boost_tag(), old_tag);
        let updated_sha = crate::eval::sha256_hex(replacement.as_bytes());
        assert_eq!(updated.word_boost_tag(), format!("+wb:{}", &updated_sha[..8]));
        assert_ne!(updated.word_boost_tag(), old_tag);
        drop((eng_a, eng_b_reopen, updated));
        assert!(weak_a_lm.upgrade().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_cached_model_load_catches_up_and_retires_prediction_result() {
        let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -1\nㄋㄧˇ 妳 -1\nㄏㄠˇ 好 -1\nㄋㄧˇ-ㄏㄠˇ 你好 -2\n").unwrap());
        let lm = Arc::new(Lm::parse(&synthetic_sjlm(100, 1)).unwrap());
        let capped = Arc::new(CappedLexicon::new(lex.clone(), "", &lm, None).unwrap());
        for extension in ["sjlm", "sjtl"] {
            let mut engine = Engine::with_lexicon(lex.clone(), Layout::Standard);
            engine.set_lm(lm.clone(), capped.clone());
            engine.set_prediction(true).unwrap();
            engine.set_pred_async(true);
            engine.key(Key::ch('s', 0)).unwrap();
            assert!(engine.pred_pending(), "{extension}: row must be owed before the load");
            let result = engine.take_pred_job().unwrap().run();
            let path = std::env::temp_dir().join(format!(
                "shanjie-absent-pred-model-{}-{}.{}",
                std::process::id(),
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
                extension
            ));
            let loaded = if extension == "sjtl" { engine.load_tinylm(&path) } else { engine.load_lm(&path) };
            assert!(loaded.is_err(), "missing {extension} must fail");
            assert!(!engine.pred_pending(), "{extension}: failed load still catches up the owed row");
            assert!(!engine.pred.is_empty(), "{extension}: computed row is preserved");
            assert!(engine.apply_pred_job(result).unwrap().is_none(), "{extension}: old result is stale");
        }
    }

    #[test]
    fn prediction_job_keeps_the_existing_model_mapping_alive_after_engine_drop() {
        let dir = std::env::temp_dir().join(format!("shanjie-pred-map-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bigram.sjlm");
        let raw = synthetic_sjlm(100, 1);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap(); std::fs::write(&path, &raw).unwrap();
        let lm = Arc::new(Lm::load_without_classes(&path).unwrap());
        let weak = Arc::downgrade(&lm);
        let lex = Arc::new(Lexicon::parse("ㄋㄧˇ 你 -1\nㄋㄧˇ 妳 -1\nㄏㄠˇ 好 -1\nㄋㄧˇ-ㄏㄠˇ 你好 -2\n").unwrap());
        let capped = Arc::new(CappedLexicon::new(lex.clone(), "", &lm, None).unwrap());
        let mut engine = Engine::with_lexicon(lex, Layout::Standard);
        engine.set_lm(lm.clone(), capped);
        engine.set_prediction(true).unwrap();
        engine.set_pred_async(true);
        engine.key(Key::ch('s', 0)).unwrap();
        let job = engine.take_pred_job().unwrap();
        drop(lm);
        drop(engine);
        assert!(weak.upgrade().is_some(), "prediction owns the mapped model after the engine closes");
        assert!(std::fs::OpenOptions::new().write(true).truncate(true).open(&path).is_err(), "a live job prevents in-place truncation");
        let result = job.run();
        drop(result);
        drop(job);
        assert!(weak.upgrade().is_none(), "last prediction owner releases the mapping");
        drop(std::fs::OpenOptions::new().write(true).truncate(true).open(&path).unwrap());
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn sjlx_fixture(name: &str) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shanjie-sjlx-{name}-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mcbpmf-data.txt"), "ㄋㄧˇ 你 -1\nㄋㄧˇ 妳 -1\nㄏㄠˇ 好 -1\nㄋㄧˇ-ㄏㄠˇ 你好 -2\n").unwrap();
        for name in ["overlay-add.tsv", "sandhi-add.tsv", "names-add.tsv", "demote.tsv", "variant-order.tsv", "rerank-protect.tsv", "std-exempt.tsv"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        let lm = dir.join("bigram.sjlm");
        let raw = synthetic_sjlm(100, 1);
        write_model(&lm, &raw);
        let image = dir.join(LEXICON_BIN_FILE);
        (dir, lm, image)
    }

    #[test]
    fn windows_pack_switches_use_only_their_active_word_boost_tables() {
        let (dir, model, _) = sjlx_fixture("pack-boost");
        let base = dir.join("mcbpmf-data.txt");
        let mut words = std::fs::read_to_string(&base).unwrap();
        words.push_str("ㄋㄧˇ-ㄏㄠˇ 妳好 -3\nㄋㄧˇ-ㄏㄠˇ 您好 -3\n");
        std::fs::write(&base, words).unwrap();
        let packs = dir.join("packs");
        std::fs::create_dir_all(&packs).unwrap();
        std::fs::write(dir.join("word-boost.tsv"), "你好\tㄋㄧˇ ㄏㄠˇ\tbase\tfixture\n").unwrap();
        std::fs::write(packs.join("medical-add.tsv"), "ㄋㄧˇ-ㄏㄠˇ\t儞好\t-6\tmedical\n").unwrap();
        std::fs::write(packs.join("legal-add.tsv"), "ㄏㄠˇ-ㄋㄧˇ\t好你\t-6\tlegal\n").unwrap();
        let medical = "妳好\tㄋㄧˇ ㄏㄠˇ\tbase\tfixture\n";
        std::fs::write(packs.join("medical-boost.tsv"), medical).unwrap();
        std::fs::write(packs.join("legal-boost.tsv"), "您好\tㄋㄧˇ ㄏㄠˇ\tbase\tfixture\n").unwrap();

        let mut both = Engine::new_with_personal(&dir, Layout::Standard, None, PACK_MEDICAL | PACK_LEGAL).unwrap();
        both.load_lm(&model).unwrap();
        let shared = both.share().unwrap();
        let base_mark = format!("+wb:{}", &shared.word_boost.as_ref().unwrap().sha256()[..8]);
        assert!(both.word_boost_tag().starts_with(&format!("{base_mark}+pb:medical:")));
        assert!(both.word_boost_tag().contains("+pb:legal:"));
        let without = Engine::new_with_personal_shared(&shared, &model, Layout::Standard, None, 0).unwrap();
        assert_eq!(without.word_boost_tag(), base_mark);
        assert!(Arc::ptr_eq(&shared.capped_core, &without.share().unwrap().capped_core));

        let personal_path = dir.join("personal.tsv");
        std::fs::write(&personal_path, "ㄋㄧˇ 妳 -8\n").unwrap();
        let personal = Engine::new_with_personal_shared(&shared, &model, Layout::Standard, Some(&personal_path), PACK_LEGAL).unwrap();
        assert!(personal.word_boost_tag().starts_with(&format!("{base_mark}+pb:legal:")));
        assert!(!personal.lex.same_core(&both.lex));

        std::fs::write(packs.join("legal-boost.tsv"), medical).unwrap();
        assert!(Engine::new_with_personal_shared(&shared, &model, Layout::Standard, None, PACK_MEDICAL | PACK_LEGAL).is_err());
        std::fs::remove_file(packs.join("legal-add.tsv")).unwrap();
        let missing = Engine::new_with_personal_shared(&shared, &model, Layout::Standard, None, PACK_LEGAL).unwrap();
        assert_eq!(missing.word_boost_tag(), base_mark);
        drop((both, shared, without, personal, missing));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_model_index_is_validated_cached_and_held_by_prediction_jobs() {
        let (dir, lm, lexicon) = sjlx_fixture("predidx");
        crate::lexbin::write_atomic(&lexicon, &crate::lexbin::build_image(&dir).unwrap()).unwrap();
        let index = lm.with_file_name(PREDIDX_BIN_FILE);
        let mut legacy = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        legacy.load_lm(&lm).unwrap();
        assert_eq!(legacy.predidx_source(), "text");
        let shared = legacy.share().unwrap();

        let image = crate::predidx::build_image(&dir, &lm).unwrap();
        let mut bad = image.clone();
        *bad.last_mut().unwrap() ^= 1;
        crate::lexbin::write_atomic(&index, &bad).unwrap();
        let mut failed = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        assert_eq!(failed.load_lm(&lm), Err(EngineError::LoadFailed));
        assert_eq!(failed.predidx_error(), Some(crate::predidx::PredidxError::Hash));
        drop(failed);

        crate::lexbin::write_atomic(&index, &image).unwrap();
        let mut mapped = Engine::new_with_personal_shared(&shared, &lm, Layout::Standard, None, PACK_ACG).unwrap();
        assert_eq!(mapped.predidx_source(), "mmap");
        let mapped_shared = mapped.share().unwrap();
        let other_pack = Engine::new_with_personal_shared(&mapped_shared, &lm, Layout::Standard, None, 0).unwrap();
        assert!(Arc::ptr_eq(&mapped_shared.capped_core, &other_pack.share().unwrap().capped_core));

        let personal_path = dir.join("personal.tsv");
        std::fs::write(&personal_path, "ㄋㄧˇ 妳 -8\n").unwrap();
        let personal = Engine::new_with_personal_shared(&mapped_shared, &lm, Layout::Standard, Some(&personal_path), 0).unwrap();
        // A personal core has its own index, from the personal cache.
        assert_eq!(personal.predidx_source(), "mmap");
        assert!(!mapped.lex.same_core(&personal.lex));

        mapped.set_prediction(true).unwrap();
        mapped.set_pred_async(true);
        mapped.key(Key::ch('s', 0)).unwrap();
        let job = mapped.take_pred_job().unwrap();
        drop((legacy, shared, mapped, mapped_shared, other_pack, personal));
        assert!(std::fs::OpenOptions::new().write(true).truncate(true).open(&index).is_err());
        assert!(std::fs::OpenOptions::new().write(true).truncate(true).open(&lexicon).is_err());
        let retired = dir.join("retired.sjpi");
        job.run();
        drop(job);
        std::fs::rename(&index, retired).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_personal_dictionary_is_mapped_from_its_cache_and_types_as_from_the_text() {
        let (dir, lm, lexicon) = sjlx_fixture("personal-cache");
        crate::lexbin::write_atomic(&lexicon, &crate::lexbin::build_image(&dir).unwrap()).unwrap();
        let profile = dir.join("profile");
        std::fs::create_dir_all(&profile).unwrap();
        let personal = profile.join("dictionary.tsv");
        std::fs::write(&personal, "ㄋㄧˇ 妳 -0.5\nㄏㄠˇ-ㄋㄧˇ 好妳 -1\n").unwrap();
        let cache = profile.join(WINDOWS_PERSONAL_CACHE);
        let files = || {
            let mut names: Vec<_> = std::fs::read_dir(&cache).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        };
        let (rows, keys) = windows_parse_personal(&personal).unwrap();
        let text = windows_load_personal_core(&dir, &rows, &keys).unwrap();
        let readings: [&[&str]; 4] = [&["ㄋㄧˇ"], &["ㄏㄠˇ"], &["ㄋㄧˇ", "ㄏㄠˇ"], &["ㄏㄠˇ", "ㄋㄧˇ"]];
        let typed = |engine: &mut Engine| {
            let mut out = Vec::new();
            for key in ['s', 'u', '3', 'c', 'l', '3'] {
                out.push(engine.key(Key::ch(key, 0)).unwrap().candidates);
            }
            engine.key(Key::new(KeyKind::Esc)).unwrap();
            out
        };
        let mut first = Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0).unwrap();
        first.load_lm(&lm).unwrap();
        assert_eq!((first.lexicon_source(), first.predidx_source(), first.predidx_error()), ("mmap", "mmap", None));
        for reading in readings {
            let key: Vec<String> = reading.iter().map(|s| s.to_string()).collect();
            assert_eq!(first.lex.entries(&key), text.entries(&key), "{reading:?}");
        }
        let written = files();
        assert_eq!(written.len(), 2, "one core and one index: {written:?}");
        let first_typed = typed(&mut first);
        drop(first);

        // The next load maps the same files without writing them again.
        let modified = std::fs::metadata(cache.join(&written[0])).unwrap().modified().unwrap();
        let mut again = Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0).unwrap();
        again.load_lm(&lm).unwrap();
        assert_eq!((again.lexicon_source(), again.predidx_source()), ("mmap", "mmap"));
        assert_eq!(files(), written);
        assert_eq!(std::fs::metadata(cache.join(&written[0])).unwrap().modified().unwrap(), modified);
        assert_eq!(typed(&mut again), first_typed);
        drop(again);

        // A damaged cache file is written again; the dictionary still loads mapped.
        for name in &written {
            let mut bytes = std::fs::read(cache.join(name)).unwrap();
            *bytes.last_mut().unwrap() ^= 1;
            std::fs::write(cache.join(name), bytes).unwrap();
        }
        let mut repaired = Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0).unwrap();
        repaired.load_lm(&lm).unwrap();
        assert_eq!((repaired.lexicon_source(), repaired.predidx_source(), repaired.predidx_error()), ("mmap", "mmap", None));
        assert_eq!(typed(&mut repaired), first_typed);
        drop(repaired);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_stale_model_index_still_loads_and_types() {
        let (dir, lm, lexicon) = sjlx_fixture("stale-predidx");
        crate::lexbin::write_atomic(&lexicon, &crate::lexbin::build_image(&dir).unwrap()).unwrap();
        // The index of one model beside another: what an update that replaces a set's model or lexicon leaves.
        let other = dir.join("other").join("bigram.sjlm");
        write_model(&other, &synthetic_sjlm(80, 3));
        crate::lexbin::write_atomic(&other.with_file_name(PREDIDX_BIN_FILE), &crate::predidx::build_image(&dir, &lm).unwrap()).unwrap();
        let mut engine = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        engine.load_lm(&other).unwrap();
        assert_eq!(engine.predidx_source(), "text");
        assert_eq!(engine.predidx_error(), None);
        engine.key(Key::ch('s', 0)).unwrap();
        drop(engine);
        // A damaged index is still refused.
        let mut bad = std::fs::read(other.with_file_name(PREDIDX_BIN_FILE)).unwrap();
        *bad.last_mut().unwrap() ^= 1;
        crate::lexbin::write_atomic(&other.with_file_name(PREDIDX_BIN_FILE), &bad).unwrap();
        let mut damaged = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        assert_eq!(damaged.load_lm(&other), Err(EngineError::LoadFailed));
        drop(damaged);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sjlx_presence_invalidates_text_and_shared_caches_and_checks_personal_loads() {
        let (dir, lm, image) = sjlx_fixture("cache");
        let personal = dir.join("personal.tsv");
        std::fs::write(&personal, "ㄋㄧˇ 妳 -8\n").unwrap();
        let mut text = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        text.load_lm(&lm).unwrap();
        let old_shared = text.share().unwrap();
        let personal_text = Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0).unwrap();
        assert_eq!(text.lexicon_source(), "text");

        std::fs::write(&image, b"broken image").unwrap();
        assert!(Engine::new_with_personal(&dir, Layout::Standard, None, 0).is_err());
        assert!(Engine::new_with_personal_shared(&old_shared, &lm, Layout::Standard, None, PACK_ACG).is_err());
        // A personal lexicon is built from the text (then mapped from the personal cache), so a broken shipped image does not stop it.
        assert_eq!(Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0).unwrap().lexicon_source(), "mmap");

        std::fs::rename(&image, dir.join("invalid-image.sjlx")).unwrap();
        let bytes = crate::lexbin::build_image(&dir).unwrap();
        crate::lexbin::write_atomic(&image, &bytes).unwrap();
        let current = Engine::new_with_personal_shared(&old_shared, &lm, Layout::Standard, None, PACK_ACG).unwrap();
        assert_eq!(current.lexicon_source(), "mmap");
        assert!(!current.lex.same_core(&text.lex));
        let current_cached = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        assert!(current_cached.lex.same_core(&current.lex));
        let current_personal = Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0).unwrap();
        assert_eq!(current_personal.lexicon_source(), "mmap");
        assert!(!current_personal.lex.same_core(&personal_text.lex));
        assert_eq!(current_personal.lex.entries(&["ㄋㄧˇ".into()]), personal_text.lex.entries(&["ㄋㄧˇ".into()]));
        drop((current, current_cached, current_personal));
    }

    #[test]
    fn sjlx_shared_and_prediction_owners_keep_the_mapped_image_after_it_is_replaced() {
        // Upstream's contract: installs replace the image by rename; mapped owners keep the old view.
        let (dir, lm, image) = sjlx_fixture("lifetime");
        let retired = dir.join("retired.sjlx");
        crate::lexbin::write_atomic(&image, &crate::lexbin::build_image(&dir).unwrap()).unwrap();
        let mut engine = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        assert_eq!(engine.lexicon_source(), "mmap");
        engine.load_lm(&lm).unwrap();
        let shared = engine.share().unwrap();
        drop(engine);
        let mut engine = Engine::new_with_personal_shared(&shared, &lm, Layout::Standard, None, 0).unwrap();
        assert!(shared.lex_core.same_core(&engine.lex));
        engine.set_prediction(true).unwrap();
        engine.set_pred_async(true);
        engine.key(Key::ch('s', 0)).unwrap();
        let job = engine.take_pred_job().unwrap();
        drop((engine, shared));
        assert!(std::fs::OpenOptions::new().write(true).truncate(true).open(&image).is_err(), "a mapped image cannot be truncated");
        std::fs::rename(&image, &retired).unwrap();
        drop(job.run());
    }
}

type FileStamp = Vec<(std::path::PathBuf, u64, Option<std::time::SystemTime>)>;
type UpgradedTables = (
    Option<Arc<DigitTable>>,
    Option<Option<Arc<MixedTable>>>,
    Option<Arc<EnglishTable>>,
    Option<Arc<AutoTable>>,
    Option<Arc<WordBoost>>,
);
#[derive(Clone)]
struct WeakTables {
    digit: Option<Weak<DigitTable>>,
    mixed: Option<Weak<MixedTable>>,
    en: Option<Weak<EnglishTable>>,
    auto: Option<Weak<AutoTable>>,
    word_boost: Option<Weak<WordBoost>>,
}
impl WeakTables {
    fn from_engine(engine: &Engine) -> Self {
        Self {
            digit: engine.digit_table.as_ref().map(Arc::downgrade),
            mixed: engine.mixed.as_ref().map(Arc::downgrade),
            en: engine.en_table.as_ref().map(Arc::downgrade),
            auto: engine.auto_table.as_ref().map(Arc::downgrade),
            word_boost: engine.word_boost_file.as_ref().map(Arc::downgrade),
        }
    }
    fn upgrade(&self) -> Option<UpgradedTables> {
        let digit = match &self.digit { Some(w) => Some(w.upgrade()?), None => None };
        let mixed = match &self.mixed { Some(w) => Some(w.upgrade()?), None => None };
        let en = match &self.en { Some(w) => Some(w.upgrade()?), None => None };
        let auto = match &self.auto { Some(w) => Some(w.upgrade()?), None => None };
        let word_boost = match &self.word_boost { Some(w) => Some(w.upgrade()?), None => None };
        Some((digit, Some(mixed), en, auto, word_boost))
    }
}
type CoreCache = Vec<(FileStamp, crate::WeakCore, WeakTables)>;
type LexCache = Vec<((u32, FileStamp), Weak<Lexicon>, WeakTables)>;
type LmCache = Vec<(FileStamp, Weak<Lm>)>;
type CappedCoreCache = Vec<(
    FileStamp,
    crate::WeakCore,
    Weak<Lm>,
    Weak<crate::lm::CappedCore>,
    Option<Weak<crate::reading::ReadingDecode>>,
)>;
type SessionModelCache = Vec<(
    (FileStamp, Option<String>),
    Weak<Lexicon>,
    Weak<Lm>,
    Weak<CappedLexicon>,
    Option<(Weak<DigitTable>, Weak<DigitCache>)>,
)>;

static CORE_CACHE: OnceLock<Mutex<CoreCache>> = OnceLock::new();
static LEX_CACHE: OnceLock<Mutex<LexCache>> = OnceLock::new();
static LM_CACHE: OnceLock<Mutex<LmCache>> = OnceLock::new();
static CAPPED_CORE_CACHE: OnceLock<Mutex<CappedCoreCache>> = OnceLock::new();
static SESSION_MODEL_CACHE: OnceLock<Mutex<SessionModelCache>> = OnceLock::new();

/// Whether `path` is the main model `shared` was built from: the session cache knows the file under its current stamp,
/// otherwise its SHA-256 is compared once.
fn model_matches_shared(path: &Path, lm: &Arc<Lm>) -> bool {
    if path.extension().is_none_or(|x| x != "sjlm") {
        return false;
    }
    let Ok(stamp) = model_stamp(path) else { return false };
    let cached = LM_CACHE.get_or_init(Default::default).lock().ok().and_then(|cache| {
        cache.iter().find(|(key, _)| key == &stamp).and_then(|(_, weak)| weak.upgrade())
    });
    if cached.is_some_and(|cached| Arc::ptr_eq(&cached, lm)) {
        return true;
    }
    std::fs::read(path).is_ok_and(|bytes| crate::eval::sha256_hex(&bytes) == lm.sha256())
}
/// The main model with the files that load with it (`Lm::load` reads them beside it).
fn model_stamp(path: &Path) -> Result<FileStamp, EngineError> {
    let folder = path.parent().ok_or(EngineError::LoadFailed)?;
    let mut paths = vec![path.to_owned()];
    if folder.join("classes.sjc").exists() { paths.push(folder.join("classes.sjc")); }
    for side in ["kn.sjkn", "trigram.sjt3", "trigram-chat.sjt3"].map(|name| folder.join(name)) {
        if side.exists() {
            paths.push(side);
        }
    }
    stamp_files(paths)
}
fn stamp_files(paths: Vec<std::path::PathBuf>) -> Result<FileStamp, EngineError> {
    paths
        .into_iter()
        .map(|p| {
            let m = std::fs::metadata(&p).map_err(|_| EngineError::LoadFailed)?;
            Ok((p, m.len(), m.modified().ok()))
        })
        .collect()
}
fn core_resource_stamp(data: &Path, personal: Option<&Path>) -> Result<FileStamp, EngineError> {
    let mut paths: Vec<_> = [
        "mcbpmf-data.txt",
        "overlay-add.tsv",
        "sandhi-add.tsv",
        "names-add.tsv",
        "demote.tsv",
        "variant-order.tsv",
        "rerank-protect.tsv",
        "std-exempt.tsv",
    ]
    .iter()
    .map(|name| data.join(name))
    .collect();
    if let Some(p) = personal {
        paths.push(p.to_owned());
    }
    // Optional like the pack: present files are part of the key, a missing one is not an error.
    for name in ["digits.tsv", "mixed-words.tsv", "english-next.tsv", "english.tsv", WORD_BOOST_FILE] {
        let file = data.join(name);
        if file.is_file() { paths.push(file); }
    }
    let mut stamp = stamp_files(paths)?;
    let image = data.join(LEXICON_BIN_FILE);
    match std::fs::symlink_metadata(&image) {
        Ok(_) => {
            // Identify real targets as well as the lookup paths. A development
            // symlink can be retargeted while its former target is still mapped.
            let mut targets = Vec::new();
            for (i, name) in crate::lexbin::SOURCES.into_iter().enumerate() {
                let p = data.join(name);
                if i < crate::lexbin::REQUIRED_SOURCES || p.exists() {
                    targets.push(p.canonicalize().map_err(|_| EngineError::LoadFailed)?);
                }
            }
            targets.push(image.canonicalize().map_err(|_| EngineError::LoadFailed)?);
            stamp.extend(stamp_files(targets)?);
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(EngineError::LoadFailed),
    }
    Ok(stamp)
}
fn resource_stamp(data: &Path, packs: u32, mut stamp: FileStamp) -> Result<FileStamp, EngineError> {
    let mut pack_paths = Vec::new();
    // A missing pack file contributes nothing, so it is absent from the stamp rather than an error.
    for (flag, name) in PACK_FILES {
        let pack = data.join("packs").join(name);
        if packs & flag != 0 && pack.is_file() {
            pack_paths.push(pack);
        }
    }
    stamp.extend(stamp_files(pack_paths)?);
    Ok(stamp)
}
fn remember_lex_entry(core_stamp: FileStamp, full_stamp: (u32, FileStamp), engine: &Engine) -> Result<(), EngineError> {
    let tables = WeakTables::from_engine(engine);
    {
        let mut core_cache = CORE_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
        core_cache.retain(|(k, core, _)| core.is_alive() && k != &core_stamp);
        core_cache.push((core_stamp, engine.lex.windows_weak_core(), tables.clone()));
    }
    {
        let mut lex_cache = LEX_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
        lex_cache.retain(|(k, lex, _)| lex.strong_count() > 0 && k != &full_stamp);
        lex_cache.push((full_stamp, Arc::downgrade(&engine.lex), tables));
    }
    Ok(())
}
impl Engine {
    pub fn new_with_personal(
        data: &Path,
        layout: Layout,
        personal: Option<&Path>,
        packs: u32,
    ) -> Result<Engine, EngineError> {
        if packs & !PACK_ALL != 0 {
            return Err(EngineError::LoadFailed);
        }
        let core_stamp = core_resource_stamp(data, personal)?;
        let full_stamp = (packs, resource_stamp(data, packs, core_stamp.clone())?);
        {
            let mut cache = LEX_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|(_, lex, _)| lex.strong_count() > 0);
            if let Some(index) = cache.iter().position(|(key, _, _)| key == &full_stamp) {
                let entry = cache.remove(index);
                if let (Some(lex), Some((digit, mixed, en, auto, word_boost))) = (entry.1.upgrade(), entry.2.upgrade()) {
                    let mut engine = Engine::with_lexicon(lex, layout);
                    engine.data_dir = Some(data.to_owned());
                    engine.windows_personal_lexicon = personal.is_some();
                    engine.digit_table = digit;
                    engine.mixed = mixed.flatten();
                    engine.en_table = en;
                    engine.auto_table = auto;
                    (engine.word_boost_file, engine.word_boost) = load_word_boosts(
                        data, Some((&data.join("packs"), packs)), true, word_boost.as_ref(),
                    ).map_err(|_| EngineError::LoadFailed)?;
                    cache.push(entry);
                    return Ok(engine);
                }
            }
        }
        let cached_core = {
            let mut cache = CORE_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|(_, core, _)| core.is_alive());
            cache.iter().position(|(key, _, _)| key == &core_stamp).and_then(|index| {
                let entry = cache.remove(index);
                let upgraded = entry.1.upgrade().zip(entry.2.upgrade());
                if upgraded.is_some() {
                    cache.push(entry);
                }
                upgraded
            })
        };
        let engine = if let Some((core, tables)) = cached_core {
            Engine::new_with_personal_over(data, layout, personal, packs, Some(&core), Some(tables))?
        } else {
            let engine = Engine::new_with_personal_uncached(data, layout, personal, packs)?;
            count_windows_load(false);
            engine
        };
        if full_stamp.1 != resource_stamp(data, packs, core_resource_stamp(data, personal)?)? {
            return Err(EngineError::LoadFailed);
        }
        remember_lex_entry(core_stamp, full_stamp, &engine)?;
        Ok(engine)
    }
    pub fn load_lm(&mut self, path: &Path) -> Result<(), EngineError> {
        self.load_lm_with_shared(path, None)
    }
    pub fn new_with_personal_shared(
        shared: &Shared, model: &Path, layout: Layout, personal: Option<&Path>, packs: u32,
    ) -> Result<Engine, EngineError> {
        if packs & !PACK_ALL != 0 || !model_matches_shared(model, &shared.lm) {
            return Err(EngineError::LoadFailed);
        }
        let mut e = if personal.is_none() {
            let core_stamp = core_resource_stamp(&shared.data_dir, None)?;
            let full_stamp = (packs, resource_stamp(&shared.data_dir, packs, core_stamp.clone())?);
            let cached_lex = {
                let mut cache = LEX_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
                cache.retain(|(_, lex, _)| lex.strong_count() > 0);
                cache.iter().position(|(key, _, _)| key == &full_stamp).and_then(|index| {
                    let entry = cache.remove(index);
                    let upgraded = entry.1.upgrade().zip(entry.2.upgrade());
                    if upgraded.is_some() {
                        cache.push(entry);
                    }
                    upgraded
                })
            };
            if let Some((lex, (digit, mixed, en, auto, word_boost))) = cached_lex {
                let mut engine = Engine::with_lexicon(lex, layout);
                engine.data_dir = Some(shared.data_dir.clone());
                engine.digit_table = digit;
                engine.mixed = mixed.flatten();
                engine.en_table = en;
                engine.auto_table = auto;
                (engine.word_boost_file, engine.word_boost) = load_word_boosts(
                    &shared.data_dir, Some((&shared.data_dir.join("packs"), packs)), true, word_boost.as_ref(),
                ).map_err(|_| EngineError::LoadFailed)?;
                engine
            } else {
                // Reuse a shared core only when it belongs to the currently stamped sources.
                // A shared engine backed by text may predate a newly published SJLX.
                let cached_mixed = {
                    let mut cache = CORE_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
                    cache.retain(|(_, core, _)| core.is_alive());
                    cache.iter().find(|(k, core, _)| k == &core_stamp && core.matches(&shared.lex_core))
                        .map(|(_, _, tables)| tables.mixed.as_ref().and_then(Weak::upgrade))
                };
                if let Some(mixed) = cached_mixed {
                    // A dead weak table is regenerated by new_with_personal_over.
                    let tables = (shared.digit_table.clone(), mixed.map(Some), shared.en_table.clone(), shared.auto_table.clone(), shared.word_boost.clone());
                    let engine = Engine::new_with_personal_over(
                        &shared.data_dir, layout, None, packs, Some(&shared.lex_core), Some(tables),
                    )?;
                    if full_stamp.1 != resource_stamp(&shared.data_dir, packs, core_resource_stamp(&shared.data_dir, None)?)? {
                        return Err(EngineError::LoadFailed);
                    }
                    remember_lex_entry(core_stamp, full_stamp, &engine)?;
                    engine
                } else {
                    Engine::new_with_personal(&shared.data_dir, layout, None, packs)?
                }
            }
        } else {
            Engine::new_with_personal(&shared.data_dir, layout, personal, packs)?
        };
        e.load_lm_with_shared(model, Some(shared))?;
        e.set_tinylm(shared.tinylm.clone());
        if let Some(table) = &shared.colloquial {
            e.colloquial = Some(Arc::new(e.colloquial_on(table.clone())));
        }
        Ok(e)
    }
    fn load_lm_with_shared(&mut self, path: &Path, shared: Option<&Shared>) -> Result<(), EngineError> {
        self.catch_up_pred();
        self.predidx_error = None;
        self.lmidx_error = None;
        if self.data_dir.is_none() {
            return Err(EngineError::LoadFailed);
        }
        // Models under other names (test fixtures) are not shared.
        if path.extension().is_none_or(|x| x != "sjlm") {
            return self.load_lm_uncached(path);
        }
        // The class pairing and side files are part of the load contract, even after another session already holds the model.
        let lm_stamp = model_stamp(path)?;
        let mut stamp = lm_stamp.clone();
        let folder = path.parent().ok_or(EngineError::LoadFailed)?;
        let index = folder.join(PREDIDX_BIN_FILE);
        let map_index = !self.windows_personal_lexicon
            && !matches!(std::fs::symlink_metadata(&index), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
        if map_index {
            stamp.extend(stamp_files(vec![index])?);
        }
        // The lexicon stamp only tracks metadata. Include the checked boost
        // content so a same-size update cannot reuse a stale capped table.
        let boost_sha = self.word_boost.as_ref().map(|table| table.sha256().to_owned());
        let other = if self.profile == Profile::Chat { Profile::Formal } else { Profile::Chat };
        {
            let mut cache = SESSION_MODEL_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|(_, lex, lm, capped, _)| lex.strong_count() > 0 && lm.strong_count() > 0 && capped.strong_count() > 0);
            if let Some(index) = cache.iter().position(|((key, sha), lex, lm, _, _)| {
                key == &stamp && sha == &boost_sha && lex.upgrade().is_some_and(|l| Arc::ptr_eq(&l, &self.lex))
                    && lm.upgrade().is_some_and(|l| !l.tri_loaded(other))
            }) {
                let entry = cache.remove(index);
                if let (Some(lm), Some(capped)) = (entry.2.upgrade(), entry.3.upgrade()) {
                    self.invalidate();
                    self.lm = Some(LmState { lm, capped });
                    self.set_tinylm(None);
                    self.digit_cache = entry.4.as_ref().and_then(|(table, dc)| {
                        let table = table.upgrade()?;
                        let dc = dc.upgrade()?;
                        self.digit_table.as_ref().is_some_and(|own| Arc::ptr_eq(own, &table)).then_some(dc)
                    });
                    self.en_words = None;
                    self.en_cache();
                    self.digit_env();
                    cache.push(entry);
                    return Ok(());
                }
            }
        }
        let lm = if let Some(shared) = shared {
            shared.lm.clone()
        } else {
            let cached_lm = {
                let mut cache = LM_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
                cache.retain(|(_, lm)| lm.strong_count() > 0);
                cache.iter().position(|(key, lm)| key == &lm_stamp && lm.upgrade().is_some_and(|l| !l.tri_loaded(other))).and_then(|index| {
                    let entry = cache.remove(index);
                    let upgraded = entry.1.upgrade();
                    if upgraded.is_some() {
                        cache.push(entry);
                    }
                    upgraded
                })
            };
            if let Some(lm) = cached_lm {
                lm
            } else {
                // A model without a class table beside it loads without the class term, as before (fixtures, user packages).
                // Upstream S2k: a model without its classes.sjc is a failed load, never a class-less model.
                let forced = LMIDX_BIN.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let idx = forced.as_deref().map_or(crate::lm::LmIdxFrom::Beside, crate::lm::LmIdxFrom::File);
                let loaded = Arc::new(Lm::load_indexed_for_profile(path, idx, self.profile).map_err(|e| {
                    if let crate::lm::LmError::Index(kind) = e { self.lmidx_error = Some(kind); }
                    EngineError::LoadFailed
                })?);
                count_windows_load(true);
                let mut cache = LM_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
                cache.retain(|(key, lm)| lm.strong_count() > 0 && !(key == &lm_stamp && lm.upgrade().is_some_and(|l| !l.tri_loaded(other))));
                cache.push((lm_stamp.clone(), Arc::downgrade(&loaded)));
                loaded
            }
        };
        // Only pass `shared` into `install_lm` when both engines share the same lexicon core,
        // so a personal dictionary with single-syllable rows never reuses a non-personal reading table.
        // Mapped cores are reused through the file-stamped cache below.
        if let Some(shared) = shared.filter(|s| s.lex_core.same_core(&self.lex)
            && !map_index && s.capped_core.index_source() == "text") {
            self.install_lm_with_index(lm.clone(), Some(shared), Some(folder))?;
        } else {
            let reused_core = {
                let mut cache = CAPPED_CORE_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
                cache.retain(|(_, core, clm, capped_core, _)| {
                    core.is_alive() && clm.strong_count() > 0 && capped_core.strong_count() > 0
                });
                cache.iter().find_map(|(key, core, clm, capped_core, reading)| {
                    if key != &stamp || !core.matches(&self.lex) {
                        return None;
                    }
                    let clm = clm.upgrade()?;
                    if !Arc::ptr_eq(&clm, &lm) {
                        return None;
                    }
                    let capped_core = capped_core.upgrade()?;
                    let reading = reading.as_ref().and_then(Weak::upgrade);
                    Some((capped_core, reading))
                })
            };
            if let Some((capped_core, reading)) = reused_core {
                let dir = self.data_dir.clone().ok_or(EngineError::LoadFailed)?;
                let temp_shared = Shared {
                    data_dir: dir,
                    lex_core: Arc::new(self.lex.core_view()),
                    capped_core,
                    lm: lm.clone(),
                    tinylm: None,
                    colloquial: None,
                    reading,
                    src_pack_single: false,
                    digit_table: None,
                    en_table: None,
                    auto_table: None,
                    word_boost: self.word_boost_file.clone(),
                };
                self.install_lm_with_index(lm.clone(), Some(&temp_shared), Some(folder))?;
            } else {
                self.install_lm_with_index(lm.clone(), None, Some(folder))?;
            }
        }
        // A downloaded set (outside the data folder) whose index was missing or stale: write one for the next load.
        if !self.windows_personal_lexicon && self.predidx_source() == "text" {
            if let Some(data) = self.data_dir.as_deref().filter(|data| !folder.starts_with(data)) {
                windows_refresh_index(data, path);
            }
        }
        let state = self.lm.as_ref().unwrap();
        {
            let mut cache = LM_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|(key, clm)| clm.strong_count() > 0 && key != &lm_stamp);
            cache.push((lm_stamp, Arc::downgrade(&state.lm)));
        }
        {
            let base_reading = (!self.lex.layer_has_single()).then(|| state.capped.reading_table().map(Arc::downgrade)).flatten();
            let mut cache = CAPPED_CORE_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|(_, core, clm, capped_core, _)| {
                core.is_alive() && clm.strong_count() > 0 && capped_core.strong_count() > 0
            });
            if let Some(existing) = cache.iter_mut().find(|(key, core, clm, _, _)| {
                key == &stamp && core.matches(&self.lex) && clm.upgrade().is_some_and(|l| Arc::ptr_eq(&l, &state.lm))
            }) {
                if existing.4.as_ref().and_then(Weak::upgrade).is_none() && base_reading.is_some() {
                    existing.4 = base_reading;
                }
            } else {
                cache.push((
                    stamp.clone(),
                    self.lex.windows_weak_core(),
                    Arc::downgrade(&state.lm),
                    Arc::downgrade(state.capped.core()),
                    base_reading,
                ));
            }
        }
        {
            let digits = self.digit_table.as_ref().zip(self.digit_cache.as_ref()).map(|(t, d)| (Arc::downgrade(t), Arc::downgrade(d)));
            let mut cache = SESSION_MODEL_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|((key, sha), lex, clm, capped, _)| {
                lex.strong_count() > 0 && clm.strong_count() > 0 && capped.strong_count() > 0
                    && !(key == &stamp && sha == &boost_sha && lex.upgrade().is_some_and(|l| Arc::ptr_eq(&l, &self.lex)))
            });
            cache.push(((stamp, boost_sha), Arc::downgrade(&self.lex), Arc::downgrade(&state.lm), Arc::downgrade(&state.capped), digits));
        }
        Ok(())
    }
    /// Whether two engines use the same digit tables (tests).
    #[doc(hidden)]
    pub fn windows_shares_digit_cache(&self, other: &Engine) -> bool {
        self.digit_cache.as_ref().zip(other.digit_cache.as_ref()).is_some_and(|(a, b)| Arc::ptr_eq(a, b))
    }
}
impl Engine{
    pub fn load_tinylm(&mut self,path:&Path)->Result<(),EngineError>{
        self.catch_up_pred();
        type CachedTiny=(std::path::PathBuf,u64,Option<std::time::SystemTime>,String,Option<[u8;32]>,Weak<TinyLm>);
        static CACHE:OnceLock<Mutex<Vec<CachedTiny>>>=OnceLock::new();
        let lm=self.lm.as_ref().ok_or(EngineError::LoadFailed)?;
        let sha=lm.lm.sha256().to_owned();let kn=lm.lm.kn_sha256();
        let meta=std::fs::metadata(path).map_err(|_|EngineError::LoadFailed)?;
        let key=(path.to_owned(),meta.len(),meta.modified().ok(),sha,kn);
        {
            let mut cache=CACHE.get_or_init(Default::default).lock().map_err(|_|EngineError::LoadFailed)?;
            cache.retain(|e|e.5.strong_count()>0);
            if let Some(tiny)=cache.iter().find_map(|e|(e.0==key.0&&e.1==key.1&&e.2==key.2&&e.3==key.3&&e.4==key.4).then(||e.5.upgrade()).flatten()){
                self.invalidate();self.set_tinylm(Some(tiny));return Ok(());
            }
        }
        self.load_tinylm_uncached(path)?;
        let tiny=self.tinylm.as_ref().unwrap().clone();
        let mut cache=CACHE.get_or_init(Default::default).lock().map_err(|_|EngineError::LoadFailed)?;
        cache.retain(|e|e.5.strong_count()>0&&!(e.0==key.0&&e.1==key.1&&e.2==key.2&&e.3==key.3&&e.4==key.4));
        cache.push((key.0,key.1,key.2,key.3,key.4,Arc::downgrade(&tiny)));Ok(())
    }
    /// The colloquial k mask belongs to the immutable lexicon, including personal
    /// replacements and the selected packs. Reuse the table across pack layers and
    /// reuse the full Colloquial only with the same lexicon.
    pub fn load_colloquial(&mut self, path: &Path) -> Result<(), EngineError> {
        type CachedColloquial = (std::path::PathBuf, u64, Option<std::time::SystemTime>, Weak<Lexicon>, Weak<Colloquial>);
        type CachedTable = (std::path::PathBuf, u64, Option<std::time::SystemTime>, Weak<ColloquialTable>);
        static CACHE: OnceLock<Mutex<Vec<CachedColloquial>>> = OnceLock::new();
        static TABLE_CACHE: OnceLock<Mutex<Vec<CachedTable>>> = OnceLock::new();
        self.data_dir.as_ref().ok_or(EngineError::LoadFailed)?;
        let meta = std::fs::metadata(path).map_err(|_| EngineError::LoadFailed)?;
        let (len, modified) = (meta.len(), meta.modified().ok());
        {
            let mut cache = CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            cache.retain(|e| e.3.strong_count() > 0 && e.4.strong_count() > 0);
            if let Some(col) = cache.iter().find_map(|entry| {
                (entry.0 == path && entry.1 == len && entry.2 == modified
                    && entry.3.upgrade().is_some_and(|l| Arc::ptr_eq(&l, &self.lex)))
                    .then(|| entry.4.upgrade())
                    .flatten()
            }) {
                self.invalidate();
                self.colloquial = Some(col);
                return Ok(());
            }
        }
        let cached_table = {
            let mut tables = TABLE_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            tables.retain(|e| e.3.strong_count() > 0);
            tables.iter().find_map(|entry| {
                (entry.0 == path && entry.1 == len && entry.2 == modified)
                    .then(|| entry.3.upgrade())
                    .flatten()
            })
        };
        if let Some(table) = cached_table {
            self.invalidate();
            self.colloquial = Some(Arc::new(self.colloquial_on(table)));
        } else {
            self.load_colloquial_uncached(path)?;
            let table = self.colloquial.as_ref().unwrap().table().clone();
            let mut tables = TABLE_CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
            tables.retain(|e| e.3.strong_count() > 0 && !(e.0 == path && e.1 == len && e.2 == modified));
            tables.push((path.to_owned(), len, modified, Arc::downgrade(&table)));
        }
        let col = self.colloquial.as_ref().unwrap().clone();
        let mut cache = CACHE.get_or_init(Default::default).lock().map_err(|_| EngineError::LoadFailed)?;
        cache.retain(|e| {
            e.3.strong_count() > 0 && e.4.strong_count() > 0
                && !(e.0 == path && e.1 == len && e.2 == modified && e.3.upgrade().is_some_and(|l| Arc::ptr_eq(&l, &self.lex)))
        });
        cache.push((path.to_owned(), len, modified, Arc::downgrade(&self.lex), Arc::downgrade(&col)));
        Ok(())
    }
}

/// Read-only word checks share the same immutable resources as input sessions.
/// The base lexicon excludes personal additions and LM vocabulary expansion.
pub fn windows_base_lexicon(data:&Path)->Result<Arc<Lexicon>,EngineError> {
    Ok(Engine::new_with_personal(data,Layout::Standard,None,PACK_ALL)?.lex.clone())
}
pub fn windows_model_contains(data:&Path,path:&Path,word:&str)->Result<bool,EngineError> {
    let mut engine=Engine::new_with_personal(data,Layout::Standard,None,PACK_ALL)?;
    engine.load_lm(path)?;
    Ok(engine.lm.as_ref().is_some_and(|state|state.lm.count(word)>0))
}
