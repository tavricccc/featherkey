// Appended to the prepared engine.rs after resident_windows.rs: lexicon and model caches shared by engines.
#[cfg(test)]
mod windows_pack_cache_tests {
    use super::*;

    #[test]
    fn personal_and_cached_lexicons_keep_pack_layer_and_release_when_dropped() {
        let dir = std::env::temp_dir().join(format!(
            "shanjie-pack-cache-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(dir.join("packs")).unwrap();
        std::fs::write(dir.join("bopomola-data.txt"), "ㄋㄧˇ 你 -1\nㄓˊ 值 -1\n").unwrap();
        for name in [
            "overlay-add.tsv",
            "sandhi-add.tsv",
            "names-add.tsv",
            "demote.tsv",
            "variant-order.tsv",
            "rerank-protect.tsv",
            "std-exempt.tsv",
        ] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        std::fs::write(
            dir.join("packs/acg-add.tsv"),
            "ㄇㄠ-ㄆㄠ-ㄇㄠ\t貓泡貓\t-7\tacg-oov\n",
        )
        .unwrap();
        std::fs::write(dir.join("packs/beauty-add.tsv"), "ㄇㄠ\t貓\t-7\tbeauty\n").unwrap();
        std::fs::write(
            dir.join("packs/it-add.tsv"),
            "ㄉㄧㄢˋ-ㄋㄠˇ\t電腦\t-7\tit\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("packs/quotes-add.tsv"),
            "ㄋㄧˇ-ㄏㄠˇ\t你好\t-7\tquotes\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("english-next.tsv"),
            "E\trust\t10\nW\trust\t值\t1\n",
        )
        .unwrap();
        std::fs::write(dir.join("mixed-words.tsv"), "cp\tㄓˊ\tCP值\t100\n").unwrap();
        std::fs::write(
            dir.join("english.tsv"),
            "T\t1000\nN\t40\nA\t10\nE\tspeech\t10\n",
        )
        .unwrap();
        std::fs::write(dir.join(WORD_BOOST_FILE), "值\tㄓˊ\tbase\tcache fixture\n").unwrap();
        let personal = dir.join("personal.tsv");
        std::fs::write(&personal, "ㄋㄧˇ 妳 -2\nㄇㄠ-ㄆㄠ-ㄇㄠ 貓泡貓 -1\n").unwrap();
        for personal in [None, Some(personal.as_path())] {
            let anchor = Engine::new_with_personal(&dir, Layout::Standard, personal, 0).unwrap();
            let weak_core = anchor.lex.windows_weak_core();
            let weak_boost = Arc::downgrade(anchor.word_boost.as_ref().unwrap());
            for packs in [PACK_ACG, PACK_ACG | PACK_BEAUTY] {
                let first =
                    Engine::new_with_personal(&dir, Layout::Standard, personal, packs).unwrap();
                let mut cached =
                    Engine::new_with_personal(&dir, Layout::Standard, personal, packs).unwrap();
                assert!(first.lex.same_core(&anchor.lex));
                assert!(Arc::ptr_eq(&first.lex, &cached.lex));
                assert!(first.lex.layer_stats().0 > 0);
                assert_eq!(cached.lex.layer_has_single(), packs & PACK_BEAUTY != 0);
                assert!(Arc::ptr_eq(
                    first.en_table.as_ref().unwrap(),
                    cached.en_table.as_ref().unwrap()
                ));
                assert!(Arc::ptr_eq(
                    first.mixed.as_ref().unwrap(),
                    cached.mixed.as_ref().unwrap()
                ));
                assert!(Arc::ptr_eq(
                    first.auto_table.as_ref().unwrap(),
                    cached.auto_table.as_ref().unwrap()
                ));
                assert!(Arc::ptr_eq(
                    anchor.word_boost.as_ref().unwrap(),
                    cached.word_boost.as_ref().unwrap()
                ));
                let expected_score = if personal.is_some() { -1.0 } else { -7.0 };
                let entries = cached
                    .lex
                    .entries(&["ㄇㄠ".into(), "ㄆㄠ".into(), "ㄇㄠ".into()]);
                assert_eq!(entries, [("貓泡貓".into(), expected_score)]);
                assert!(cached.lex.is_overlay_only("貓泡貓"));
                cached.set_key_scheme(1).unwrap();
                cached.set_prediction(false).unwrap();
                cached.set_english(true).unwrap();
                for pick in [0, 1] {
                    for key in [
                        Key::ch('c', MOD_SHIFT),
                        Key::ch('p', 0),
                        Key::new(KeyKind::Space),
                        Key::ch('5', 0),
                        Key::ch('6', 0),
                    ] {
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
            for mask in [
                PACK_ACG,
                PACK_BEAUTY,
                PACK_IT,
                PACK_QUOTES,
                PACK_ACG | PACK_IT,
                PACK_BEAUTY | PACK_QUOTES,
                0,
                PACK_ACG | PACK_BEAUTY,
                PACK_IT | PACK_QUOTES,
                PACK_ACG,
                PACK_BEAUTY,
                PACK_ALL,
            ] {
                let next =
                    Engine::new_with_personal(&dir, Layout::Standard, personal, mask).unwrap();
                assert!(next.lex.same_core(&current.lex));
                retired_lexes.push(Arc::downgrade(&current.lex));
                current = next;
            }
            assert_eq!(thread_loads().0, loads_before);
            assert!(retired_lexes.iter().all(|w| w.upgrade().is_none()
                || w.upgrade().is_some_and(|l| Arc::ptr_eq(&l, &current.lex))));
            drop(current);
            assert!(
                weak_core.upgrade().is_none(),
                "core releases once all engines drop"
            );
            assert!(
                weak_boost.upgrade().is_none(),
                "checked boost table releases with its last engine"
            );
        }
        let old = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        std::fs::write(dir.join(WORD_BOOST_FILE), "invalid boost row\n").unwrap();
        assert!(
            Engine::new_with_personal(&dir, Layout::Standard, None, 0).is_err(),
            "an existing cached engine must not hide a changed bad table"
        );
        std::fs::write(
            dir.join(WORD_BOOST_FILE),
            "值\tㄓˊ\tbase\tupdated cache fixture\n",
        )
        .unwrap();
        let updated = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        assert!(!Arc::ptr_eq(
            old.word_boost.as_ref().unwrap(),
            updated.word_boost.as_ref().unwrap()
        ));
        drop((old, updated));
        std::fs::write(dir.join("english.tsv"), "bad auto table\n").unwrap();
        for personal in [None, Some(personal.as_path())] {
            assert!(
                Engine::new_with_personal(&dir, Layout::Standard, personal, PACK_ACG)
                    .unwrap()
                    .auto_table
                    .is_none()
            );
        }
        std::fs::write(dir.join("english-next.tsv"), "invalid table\n").unwrap();
        assert!(Engine::new_with_personal(&dir, Layout::Standard, None, PACK_ACG).is_err());
        assert!(
            Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), PACK_ACG).is_err()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Writes `raw` with a paired classes.sjc beside it (K 0: only <s> and </s> have a class), as upstream's loader requires.
    pub(super) fn write_model(path: &std::path::Path, raw: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, raw).unwrap();
        let classes = crate::lm::test_classes(
            raw,
            0,
            0.8,
            &[1, 2, 0xFFFF, 0xFFFF, 0xFFFF],
            &[1.0, 1.0, 0.0, 0.0, 0.0],
            &[0.1; 9],
        );
        std::fs::write(path.with_file_name("classes.sjc"), classes).unwrap();
    }
    pub(super) fn synthetic_sjlm(ni_count: u32, nu_count: u32) -> Vec<u8> {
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
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(dir.join("packs")).unwrap();
        std::fs::create_dir_all(dir.join("models/a")).unwrap();
        std::fs::create_dir_all(dir.join("models/b")).unwrap();
        std::fs::write(
            dir.join("bopomola-data.txt"),
            "ㄋㄧˇ 你 -2\nㄋㄧˇ 妳 -2\nㄏㄠˇ 好 -1\n",
        )
        .unwrap();
        for name in [
            "overlay-add.tsv",
            "sandhi-add.tsv",
            "names-add.tsv",
            "demote.tsv",
            "variant-order.tsv",
            "rerank-protect.tsv",
            "std-exempt.tsv",
        ] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        std::fs::write(
            dir.join("packs/acg-add.tsv"),
            "ㄇㄠ-ㄆㄠ-ㄇㄠ\t貓泡貓\t-7\tacg-oov\n",
        )
        .unwrap();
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
        let mut eng_b_diff_pack =
            Engine::new_with_personal(&dir, Layout::Standard, None, PACK_ACG).unwrap();
        eng_b_diff_pack.load_lm(&map_b).unwrap();
        assert_eq!(thread_loads().1, loads_start + 2);
        assert!(Arc::ptr_eq(
            &eng_b.lm.as_ref().unwrap().lm,
            &eng_b_same.lm.as_ref().unwrap().lm
        ));
        assert!(Arc::ptr_eq(
            &eng_b.lm.as_ref().unwrap().capped,
            &eng_b_same.lm.as_ref().unwrap().capped
        ));
        assert!(eng_b_diff_pack.lex.same_core(&eng_a.lex));
        assert!(Arc::ptr_eq(
            &eng_b.lm.as_ref().unwrap().lm,
            &eng_b_diff_pack.lm.as_ref().unwrap().lm
        ));
        assert!(Arc::ptr_eq(
            eng_b.lm.as_ref().unwrap().capped.core(),
            eng_b_diff_pack.lm.as_ref().unwrap().capped.core()
        ));
        assert!(!Arc::ptr_eq(
            &eng_a.lm.as_ref().unwrap().lm,
            &eng_b_diff_pack.lm.as_ref().unwrap().lm
        ));
        assert_eq!(decode_nihao(&mut eng_b_same), "妳好");
        assert_eq!(decode_nihao(&mut eng_b_diff_pack), "妳好");

        // Shared reuse succeeds for matching model across pack switch, and refuses a mismatched model path.
        let shared_a = eng_a.share().unwrap();
        let shared_b = eng_b.share().unwrap();
        assert!(Engine::new_with_personal_shared(
            &shared_a,
            &map_b,
            Layout::Standard,
            None,
            PACK_ACG
        )
        .is_err());
        let mut eng_b_shared = Engine::new_with_personal_shared(
            &shared_b,
            &map_b,
            Layout::Standard,
            None,
            PACK_ACG | PACK_BEAUTY,
        )
        .unwrap();
        assert_eq!(thread_loads().1, loads_start + 2);
        assert!(Arc::ptr_eq(
            &eng_b.lm.as_ref().unwrap().lm,
            &eng_b_shared.lm.as_ref().unwrap().lm
        ));
        assert!(Arc::ptr_eq(
            eng_b.lm.as_ref().unwrap().capped.core(),
            eng_b_shared.lm.as_ref().unwrap().capped.core()
        ));
        assert_eq!(decode_nihao(&mut eng_b_shared), "妳好");

        // Dropping every engine/shared of model B releases its weak cache entries while model A stays alive.
        drop((
            eng_b,
            eng_b_same,
            eng_b_diff_pack,
            eng_b_shared,
            shared_b,
            shared_a,
        ));
        assert!(
            weak_b_lm.upgrade().is_none(),
            "model B Lm must release once its engines drop"
        );
        assert!(
            weak_b_core.upgrade().is_none(),
            "model B CappedCore must release once its engines drop"
        );
        assert!(
            weak_a_lm.upgrade().is_some(),
            "model A Lm stays alive while eng_a is open"
        );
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
        std::fs::File::options()
            .write(true)
            .open(&boost_path)
            .unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(before.modified().unwrap()))
            .unwrap();
        let after = std::fs::metadata(&boost_path).unwrap();
        assert_eq!(
            (after.len(), after.modified().unwrap()),
            (before.len(), before.modified().unwrap())
        );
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
        assert_eq!(
            updated.word_boost_tag(),
            format!("+wb:{}", &updated_sha[..8])
        );
        assert_ne!(updated.word_boost_tag(), old_tag);
        drop((eng_a, eng_b_reopen, updated));
        assert!(weak_a_lm.upgrade().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_cached_model_load_catches_up_and_retires_prediction_result() {
        let lex = Arc::new(
            Lexicon::parse("ㄋㄧˇ 你 -1\nㄋㄧˇ 妳 -1\nㄏㄠˇ 好 -1\nㄋㄧˇ-ㄏㄠˇ 你好 -2\n").unwrap(),
        );
        let lm = Arc::new(Lm::parse(&synthetic_sjlm(100, 1)).unwrap());
        let capped = Arc::new(CappedLexicon::new(lex.clone(), "", &lm, None).unwrap());
        for extension in ["sjlm", "sjtl"] {
            let mut engine = Engine::with_lexicon(lex.clone(), Layout::Standard);
            engine.set_lm(lm.clone(), capped.clone());
            engine.set_prediction(true).unwrap();
            engine.set_pred_async(true);
            engine.key(Key::ch('s', 0)).unwrap();
            assert!(
                engine.pred_pending(),
                "{extension}: row must be owed before the load"
            );
            let result = engine.take_pred_job().unwrap().run();
            let path = std::env::temp_dir().join(format!(
                "shanjie-absent-pred-model-{}-{}.{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                extension
            ));
            let loaded = if extension == "sjtl" {
                engine.load_tinylm(&path)
            } else {
                engine.load_lm(&path)
            };
            assert!(loaded.is_err(), "missing {extension} must fail");
            assert!(
                !engine.pred_pending(),
                "{extension}: failed load still catches up the owed row"
            );
            assert!(
                !engine.pred.is_empty(),
                "{extension}: computed row is preserved"
            );
            assert!(
                engine.apply_pred_job(result).unwrap().is_none(),
                "{extension}: old result is stale"
            );
        }
    }

    #[test]
    fn prediction_job_keeps_the_existing_model_mapping_alive_after_engine_drop() {
        let dir = std::env::temp_dir().join(format!(
            "shanjie-pred-map-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bigram.sjlm");
        let raw = synthetic_sjlm(100, 1);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &raw).unwrap();
        let lm = Arc::new(Lm::load_without_classes(&path).unwrap());
        let weak = Arc::downgrade(&lm);
        let lex = Arc::new(
            Lexicon::parse("ㄋㄧˇ 你 -1\nㄋㄧˇ 妳 -1\nㄏㄠˇ 好 -1\nㄋㄧˇ-ㄏㄠˇ 你好 -2\n").unwrap(),
        );
        let capped = Arc::new(CappedLexicon::new(lex.clone(), "", &lm, None).unwrap());
        let mut engine = Engine::with_lexicon(lex, Layout::Standard);
        engine.set_lm(lm.clone(), capped);
        engine.set_prediction(true).unwrap();
        engine.set_pred_async(true);
        engine.key(Key::ch('s', 0)).unwrap();
        let job = engine.take_pred_job().unwrap();
        drop(lm);
        drop(engine);
        assert!(
            weak.upgrade().is_some(),
            "prediction owns the mapped model after the engine closes"
        );
        assert!(
            std::fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(&path)
                .is_err(),
            "a live job prevents in-place truncation"
        );
        let result = job.run();
        drop(result);
        drop(job);
        assert!(
            weak.upgrade().is_none(),
            "last prediction owner releases the mapping"
        );
        drop(
            std::fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(&path)
                .unwrap(),
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
