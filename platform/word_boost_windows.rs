/// Word-boost tables already checked against the lexicon files: the stamp of those files, then the table's SHA-256
/// and its row count (the evaluation-only run without names checks fewer rows of the same text).
type CheckedBoosts = Vec<(FileStamp, String, usize)>;
static CHECKED_BOOSTS: OnceLock<Mutex<CheckedBoosts>> = OnceLock::new();
#[cfg(test)]
thread_local! { static BOOST_PASSES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }

/// Upstream checks each table with its own pass over the lexicon text, for every engine. Here one pass checks the
/// shipped tables together, and it is repeated only once a table's text or a lexicon file has changed.
fn check_word_boost_rows(
    data_dir: &Path,
    path: &Path,
    source: LoadSource,
    rows: Vec<WordBoostRow>,
    text: &str,
    label: &str,
) -> Result<WordBoost, LoadError> {
    // Without a stamp or the lock the table is checked on its own, as upstream does.
    if let (Some(stamp), Ok(mut checked)) = (
        boost_source_stamp(data_dir),
        CHECKED_BOOSTS.get_or_init(Default::default).lock(),
    ) {
        let sha = crate::eval::sha256_hex(text.as_bytes());
        let holds = |checked: &CheckedBoosts| {
            checked
                .iter()
                .any(|(of, table, count)| *of == stamp && *table == sha && *count == rows.len())
        };
        if !holds(&checked) {
            checked.retain(|(of, ..)| of[0].0 != stamp[0].0);
            checked.extend(check_boosts_together(data_dir, &stamp));
        }
        if holds(&checked) {
            return Ok(WordBoost::labeled(rows, text, label));
        }
    }
    boost_pass(data_dir, path, source, rows, text, label)
}
/// Runs the check on its own thread while the lexicon loads; `check_word_boost_rows` then finds the result or waits for it.
fn check_boosts_early(data_dir: &Path) {
    let Some(stamp) = boost_source_stamp(data_dir) else {
        return;
    };
    let checked = || CHECKED_BOOSTS.get_or_init(Default::default).lock();
    if checked().is_ok_and(|checked| checked.iter().any(|(of, ..)| *of == stamp)) {
        return;
    }
    let data_dir = data_dir.to_owned();
    let _ = std::thread::Builder::new()
        .name("Featherkey word boosts".into())
        .spawn(move || {
            if let Ok(mut checked) = checked() {
                if !checked.iter().any(|(of, ..)| *of == stamp) {
                    checked.extend(check_boosts_together(&data_dir, &stamp));
                }
            }
        });
}
fn boost_pass(
    data_dir: &Path,
    path: &Path,
    source: LoadSource,
    rows: Vec<WordBoostRow>,
    text: &str,
    label: &str,
) -> Result<WordBoost, LoadError> {
    #[cfg(test)]
    BOOST_PASSES.with(|passes| passes.set(passes.get() + 1));
    check_word_boost_rows_uncached(data_dir, path, source, rows, text, label)
}
/// The files `check_word_boost_rows_uncached` looks the rows up in.
fn boost_source_stamp(data_dir: &Path) -> Option<FileStamp> {
    stamp_files(
        ["bopomola-data.txt", "overlay-add.tsv", NAMES_FILE]
            .map(|name| data_dir.join(name))
            .to_vec(),
    )
    .ok()
}
/// The tables of `data_dir` and its packs that hold, found with one pass. Empty when any row does not, so that the
/// caller checks its own table alone and reports that table's file and line.
fn check_boosts_together(data_dir: &Path, stamp: &FileStamp) -> CheckedBoosts {
    let packs = data_dir.join("packs");
    let tables = PACK_FILES
        .iter()
        .map(|(_, add)| packs.join(add.replace("-add.tsv", "-boost.tsv")));
    let (mut rows, mut found) = (Vec::new(), Vec::new());
    for path in std::iter::once(data_dir.join(WORD_BOOST_FILE)).chain(tables) {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let Ok(table) = WordBoost::parse_rows(&text) else {
            continue;
        };
        found.push((
            stamp.clone(),
            crate::eval::sha256_hex(text.as_bytes()),
            table.len(),
        ));
        rows.extend(table);
    }
    let holds = boost_pass(
        data_dir,
        &data_dir.join(WORD_BOOST_FILE),
        LoadSource::DataDir,
        rows,
        "",
        "",
    )
    .is_ok();
    // A file replaced during the pass leaves nothing known about either version.
    if holds && boost_source_stamp(data_dir).as_ref() == Some(stamp) {
        found
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod windows_word_boost_tests {
    use super::*;

    fn passes(run: impl FnOnce()) -> u32 {
        let before = BOOST_PASSES.with(std::cell::Cell::get);
        run();
        BOOST_PASSES.with(std::cell::Cell::get) - before
    }

    #[test]
    fn tables_are_checked_once_until_a_table_or_the_lexicon_changes() {
        let dir = std::env::temp_dir().join(format!("shanjie-boost-check-{}", std::process::id()));
        let packs = dir.join("packs");
        std::fs::create_dir_all(&packs).unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        write(
            "bopomola-data.txt",
            "ㄋㄧˇ 你 -1\nㄓˊ 值 -1\nㄒㄧㄥ 星 -1\n",
        );
        write("overlay-add.tsv", "");
        write(NAMES_FILE, "");
        write(WORD_BOOST_FILE, "值\tㄓˊ\tbase\tfixture\n");
        write("packs/astro-add.tsv", "ㄒㄧㄥ\t星\t-7\tastro\n");
        write("packs/astro-boost.tsv", "星\tㄒㄧㄥ\tbase\tfixture\n");
        let load = || load_word_boosts(&dir, Some((&packs, PACK_ASTRO)), true, None);

        assert_eq!(
            passes(|| assert_eq!(load().unwrap().1.unwrap().rows().len(), 2)),
            1,
            "both tables share one pass"
        );
        assert_eq!(
            passes(|| assert_eq!(load().unwrap().1.unwrap().rows().len(), 2)),
            0,
            "unchanged files are not read again"
        );

        // A changed table is checked again, and a row the lexicon lacks is still an error naming that table.
        write(
            "packs/astro-boost.tsv",
            "星\tㄒㄧㄥ\tbase\tfixture\n你\tㄋㄧˇ\tbase\tfixture\n",
        );
        assert!(passes(|| assert_eq!(load().unwrap().1.unwrap().rows().len(), 3)) > 0);
        write("packs/astro-boost.tsv", "月\tㄩㄝˋ\tbase\tfixture\n");
        assert!(matches!(load(), Err(LoadError::Parse { file, .. }) if file == "astro-boost.tsv"));

        // So is a table whose word a new lexicon no longer has.
        write("packs/astro-boost.tsv", "星\tㄒㄧㄥ\tbase\tfixture\n");
        load().unwrap();
        write("bopomola-data.txt", "ㄋㄧˇ 你 -1\nㄓˊ 值 -1\n");
        assert!(matches!(load(), Err(LoadError::Parse { file, .. }) if file == "astro-boost.tsv"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
