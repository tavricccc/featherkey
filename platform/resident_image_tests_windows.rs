// Appended to the prepared engine.rs after resident_tests_windows.rs: mapped lexicon and index images.
#[cfg(test)]
mod windows_mapped_image_tests {
    use super::windows_pack_cache_tests::{synthetic_sjlm, write_model};
    use super::*;

    fn sjlx_fixture(name: &str) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "shanjie-sjlx-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("bopomola-data.txt"),
            "ㄋㄧˇ 你 -1\nㄋㄧˇ 妳 -1\nㄏㄠˇ 好 -1\nㄋㄧˇ-ㄏㄠˇ 你好 -2\n",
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
        let lm = dir.join("bigram.sjlm");
        let raw = synthetic_sjlm(100, 1);
        write_model(&lm, &raw);
        let image = dir.join(LEXICON_BIN_FILE);
        (dir, lm, image)
    }

    #[test]
    fn windows_pack_switches_use_only_their_active_word_boost_tables() {
        let (dir, model, _) = sjlx_fixture("pack-boost");
        let base = dir.join("bopomola-data.txt");
        let mut words = std::fs::read_to_string(&base).unwrap();
        words.push_str("ㄋㄧˇ-ㄏㄠˇ 妳好 -3\nㄋㄧˇ-ㄏㄠˇ 您好 -3\n");
        std::fs::write(&base, words).unwrap();
        let packs = dir.join("packs");
        std::fs::create_dir_all(&packs).unwrap();
        std::fs::write(
            dir.join("word-boost.tsv"),
            "你好\tㄋㄧˇ ㄏㄠˇ\tbase\tfixture\n",
        )
        .unwrap();
        std::fs::write(
            packs.join("medical-add.tsv"),
            "ㄋㄧˇ-ㄏㄠˇ\t儞好\t-6\tmedical\n",
        )
        .unwrap();
        std::fs::write(
            packs.join("legal-add.tsv"),
            "ㄏㄠˇ-ㄋㄧˇ\t好你\t-6\tlegal\n",
        )
        .unwrap();
        let medical = "妳好\tㄋㄧˇ ㄏㄠˇ\tbase\tfixture\n";
        std::fs::write(packs.join("medical-boost.tsv"), medical).unwrap();
        std::fs::write(
            packs.join("legal-boost.tsv"),
            "您好\tㄋㄧˇ ㄏㄠˇ\tbase\tfixture\n",
        )
        .unwrap();

        let mut both =
            Engine::new_with_personal(&dir, Layout::Standard, None, PACK_MEDICAL | PACK_LEGAL)
                .unwrap();
        both.load_lm(&model).unwrap();
        let shared = both.share().unwrap();
        let base_mark = format!("+wb:{}", &shared.word_boost.as_ref().unwrap().sha256()[..8]);
        assert!(both
            .word_boost_tag()
            .starts_with(&format!("{base_mark}+pb:medical:")));
        assert!(both.word_boost_tag().contains("+pb:legal:"));
        let without =
            Engine::new_with_personal_shared(&shared, &model, Layout::Standard, None, 0).unwrap();
        assert_eq!(without.word_boost_tag(), base_mark);
        assert!(Arc::ptr_eq(
            &shared.capped_core,
            &without.share().unwrap().capped_core
        ));

        let personal_path = dir.join("personal.tsv");
        std::fs::write(&personal_path, "ㄋㄧˇ 妳 -8\n").unwrap();
        let personal = Engine::new_with_personal_shared(
            &shared,
            &model,
            Layout::Standard,
            Some(&personal_path),
            PACK_LEGAL,
        )
        .unwrap();
        assert!(personal
            .word_boost_tag()
            .starts_with(&format!("{base_mark}+pb:legal:")));
        assert!(!personal.lex.same_core(&both.lex));

        std::fs::write(packs.join("legal-boost.tsv"), medical).unwrap();
        assert!(Engine::new_with_personal_shared(
            &shared,
            &model,
            Layout::Standard,
            None,
            PACK_MEDICAL | PACK_LEGAL
        )
        .is_err());
        std::fs::remove_file(packs.join("legal-add.tsv")).unwrap();
        let missing =
            Engine::new_with_personal_shared(&shared, &model, Layout::Standard, None, PACK_LEGAL)
                .unwrap();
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
        assert_eq!(
            failed.predidx_error(),
            Some(crate::predidx::PredidxError::Hash)
        );
        drop(failed);

        crate::lexbin::write_atomic(&index, &image).unwrap();
        let mut mapped =
            Engine::new_with_personal_shared(&shared, &lm, Layout::Standard, None, PACK_ACG)
                .unwrap();
        assert_eq!(mapped.predidx_source(), "mmap");
        let mapped_shared = mapped.share().unwrap();
        let other_pack =
            Engine::new_with_personal_shared(&mapped_shared, &lm, Layout::Standard, None, 0)
                .unwrap();
        assert!(Arc::ptr_eq(
            &mapped_shared.capped_core,
            &other_pack.share().unwrap().capped_core
        ));

        let personal_path = dir.join("personal.tsv");
        std::fs::write(&personal_path, "ㄋㄧˇ 妳 -8\n").unwrap();
        let personal = Engine::new_with_personal_shared(
            &mapped_shared,
            &lm,
            Layout::Standard,
            Some(&personal_path),
            0,
        )
        .unwrap();
        // A personal core has its own index, from the personal cache.
        assert_eq!(personal.predidx_source(), "mmap");
        assert!(!mapped.lex.same_core(&personal.lex));

        mapped.set_prediction(true).unwrap();
        mapped.set_pred_async(true);
        mapped.key(Key::ch('s', 0)).unwrap();
        let job = mapped.take_pred_job().unwrap();
        drop((legacy, shared, mapped, mapped_shared, other_pack, personal));
        assert!(std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&index)
            .is_err());
        assert!(std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&lexicon)
            .is_err());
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
            let mut names: Vec<_> = std::fs::read_dir(&cache)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };
        let (rows, keys) = windows_parse_personal(&personal).unwrap();
        let text = windows_load_personal_core(&dir, &rows, &keys).unwrap();
        let readings: [&[&str]; 4] = [
            &["ㄋㄧˇ"],
            &["ㄏㄠˇ"],
            &["ㄋㄧˇ", "ㄏㄠˇ"],
            &["ㄏㄠˇ", "ㄋㄧˇ"],
        ];
        let typed = |engine: &mut Engine| {
            let mut out = Vec::new();
            for key in ['s', 'u', '3', 'c', 'l', '3'] {
                out.push(engine.key(Key::ch(key, 0)).unwrap().candidates);
            }
            engine.key(Key::new(KeyKind::Esc)).unwrap();
            out
        };
        let mut first =
            Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0).unwrap();
        first.load_lm(&lm).unwrap();
        assert_eq!(
            (
                first.lexicon_source(),
                first.predidx_source(),
                first.predidx_error()
            ),
            ("mmap", "mmap", None)
        );
        for reading in readings {
            let key: Vec<String> = reading.iter().map(|s| s.to_string()).collect();
            assert_eq!(first.lex.entries(&key), text.entries(&key), "{reading:?}");
        }
        let written = files();
        assert_eq!(written.len(), 2, "one core and one index: {written:?}");
        let first_typed = typed(&mut first);
        drop(first);

        // The next load maps the same files without writing them again.
        let modified = std::fs::metadata(cache.join(&written[0]))
            .unwrap()
            .modified()
            .unwrap();
        let mut again =
            Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0).unwrap();
        again.load_lm(&lm).unwrap();
        assert_eq!(
            (again.lexicon_source(), again.predidx_source()),
            ("mmap", "mmap")
        );
        assert_eq!(files(), written);
        assert_eq!(
            std::fs::metadata(cache.join(&written[0]))
                .unwrap()
                .modified()
                .unwrap(),
            modified
        );
        assert_eq!(typed(&mut again), first_typed);
        drop(again);

        // A damaged cache file is written again; the dictionary still loads mapped.
        for name in &written {
            let mut bytes = std::fs::read(cache.join(name)).unwrap();
            *bytes.last_mut().unwrap() ^= 1;
            std::fs::write(cache.join(name), bytes).unwrap();
        }
        let mut repaired =
            Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0).unwrap();
        repaired.load_lm(&lm).unwrap();
        assert_eq!(
            (
                repaired.lexicon_source(),
                repaired.predidx_source(),
                repaired.predidx_error()
            ),
            ("mmap", "mmap", None)
        );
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
        crate::lexbin::write_atomic(
            &other.with_file_name(PREDIDX_BIN_FILE),
            &crate::predidx::build_image(&dir, &lm).unwrap(),
        )
        .unwrap();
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
        let personal_text =
            Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0).unwrap();
        assert_eq!(text.lexicon_source(), "text");

        std::fs::write(&image, b"broken image").unwrap();
        assert!(Engine::new_with_personal(&dir, Layout::Standard, None, 0).is_err());
        assert!(Engine::new_with_personal_shared(
            &old_shared,
            &lm,
            Layout::Standard,
            None,
            PACK_ACG
        )
        .is_err());
        // A personal lexicon is built from the text (then mapped from the personal cache), so a broken shipped image does not stop it.
        assert_eq!(
            Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0)
                .unwrap()
                .lexicon_source(),
            "mmap"
        );

        std::fs::rename(&image, dir.join("invalid-image.sjlx")).unwrap();
        let bytes = crate::lexbin::build_image(&dir).unwrap();
        crate::lexbin::write_atomic(&image, &bytes).unwrap();
        let current =
            Engine::new_with_personal_shared(&old_shared, &lm, Layout::Standard, None, PACK_ACG)
                .unwrap();
        assert_eq!(current.lexicon_source(), "mmap");
        assert!(!current.lex.same_core(&text.lex));
        let current_cached = Engine::new_with_personal(&dir, Layout::Standard, None, 0).unwrap();
        assert!(current_cached.lex.same_core(&current.lex));
        let current_personal =
            Engine::new_with_personal(&dir, Layout::Standard, Some(&personal), 0).unwrap();
        assert_eq!(current_personal.lexicon_source(), "mmap");
        assert!(!current_personal.lex.same_core(&personal_text.lex));
        assert_eq!(
            current_personal.lex.entries(&["ㄋㄧˇ".into()]),
            personal_text.lex.entries(&["ㄋㄧˇ".into()])
        );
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
        let mut engine =
            Engine::new_with_personal_shared(&shared, &lm, Layout::Standard, None, 0).unwrap();
        assert!(shared.lex_core.same_core(&engine.lex));
        engine.set_prediction(true).unwrap();
        engine.set_pred_async(true);
        engine.key(Key::ch('s', 0)).unwrap();
        let job = engine.take_pred_job().unwrap();
        drop((engine, shared));
        assert!(
            std::fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(&image)
                .is_err(),
            "a mapped image cannot be truncated"
        );
        std::fs::rename(&image, &retired).unwrap();
        drop(job.run());
    }
}
