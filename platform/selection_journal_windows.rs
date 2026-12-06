// Included in learn.rs: undo only mutations made by one provisional Windows selection.
enum WindowsLearningUndo {
    Updated(usize, Record),
    Appended,
    Removed(usize, Record),
}

impl Learner {
    pub(crate) fn windows_preview_active(&self) -> bool { self.windows_undo.is_some() }

    pub(crate) fn windows_begin_preview(&mut self) {
        debug_assert!(self.windows_undo.is_none());
        self.windows_undo = Some(Vec::new());
    }

    fn windows_remember(&mut self, i: usize) {
        if let Some(undo) = &mut self.windows_undo {
            undo.push(WindowsLearningUndo::Updated(i, self.records[i].clone()));
        }
    }

    pub(crate) fn windows_rollback_preview(&mut self) -> bool {
        let Some(undo) = self.windows_undo.take() else { return false };
        for change in undo.into_iter().rev() {
            match change {
                WindowsLearningUndo::Updated(i, record) => self.records[i] = record,
                WindowsLearningUndo::Appended => self.remove_at(vec![self.records.len() - 1]),
                WindowsLearningUndo::Removed(i, record) => {
                    let last = self.records.len();
                    let key = reading_key(&record.reading);
                    self.new_count += (record.context == NEWWORD) as usize;
                    if i == last {
                        self.records.push(record);
                    } else {
                        let moved = std::mem::replace(&mut self.records[i], record);
                        let bucket = self.index.get_mut(&reading_key(&moved.reading)).expect("indexed");
                        *bucket.iter_mut().find(|j| **j == i).expect("indexed") = last;
                        self.records.push(moved);
                    }
                    self.index.entry(key).or_default().push(i);
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod windows_selection_journal_tests {
    use super::*;

    #[test]
    fn provisional_selection_updates_only_touched_records_in_a_full_store() {
        let records = (0..CAPACITY).map(|i| Record {
            context: if i == 0 { "字字".into() } else { format!("字{i}") }, reading: vec!["ㄋㄧˇ".into()],
            word: "妳".into(), weight: 1.0, day: 20_000,
        }).collect();
        let mut learner = Learner::from_records(records);
        let before = learner.records.clone();
        let bucket = learner.index["ㄋㄧˇ"].as_ptr();
        learner.windows_begin_preview();
        learner.teach("字字", &["ㄋㄧˇ".into()], "你", "妳", 20_000);
        assert!((1..=3).contains(&learner.windows_undo.as_ref().unwrap().len()));
        learner.windows_rollback_preview();
        assert!(learner.records == before);
        assert_eq!(learner.index["ㄋㄧˇ"].as_ptr(), bucket, "rollback must not rebuild the index");
        assert!(!learner.windows_rollback_preview());
    }

    #[test]
    fn rollback_restores_evicted_new_words_and_their_index_positions() {
        for initial_weight in [0.5, 1.0] {
            let records = (0..NEWWORD_CAP).map(|i| Record {
                context: NEWWORD.into(), reading: vec![format!("reading{i}")],
                word: format!("word{i}"), weight: initial_weight, day: 20_000,
            }).collect();
            let mut learner = Learner::from_records(records);
            let before = learner.records.clone();
            learner.windows_begin_preview();
            learner.learn_new(&["new".into()], "new", 20_000);
            learner.halve_new(&["reading0".into()], "word0", 20_000);
            learner.windows_rollback_preview();
            assert!(learner.records == before);
            assert_eq!(learner.new_count, NEWWORD_CAP);
            for (i, record) in learner.records.iter().enumerate() {
                assert_eq!(learner.find(&record.context, &record.reading, &record.word), Some(i));
            }
        }
    }
}
// Pending counts and the last confirmed choice share the existing record format.
pub(crate) const ENTER_WORD: &str = "#enter";
pub(crate) const ENTER_WORD_CONFIRMATIONS: f64 = 3.0;
pub(crate) const ENTER_WORD_PREFERRED: f64 = 4.0;

impl Learner {
    pub(crate) fn confirm_candidate(&mut self, reading: &[String], word: &str, today: i64, touched: &mut Vec<Record>) {
        let Some(index) = self.find(ENTER_WORD, reading, word) else {
            touched.push(self.bump(ENTER_WORD, reading, word, today, 1.0));
            return;
        };
        if self.records[index].weight + 1.0 >= ENTER_WORD_CONFIRMATIONS {
            self.prefer_confirmed_candidate(reading, word, today, touched);
        } else {
            self.windows_remember(index);
            let record = &mut self.records[index];
            record.weight += 1.0;
            record.day = today;
            touched.push(record.clone());
        }
    }

    pub(crate) fn prefer_confirmed_candidate(&mut self, reading: &[String], word: &str, today: i64, touched: &mut Vec<Record>) -> bool {
        let previous = self.index.get(&reading_key(reading)).into_iter().flatten()
            .copied().find(|&i| self.records[i].context == ENTER_WORD && self.records[i].weight == ENTER_WORD_PREFERRED);
        if let Some(i) = previous {
            if self.records[i].word == word { return false; }
            self.windows_remember(i);
            self.records[i].weight = ENTER_WORD_CONFIRMATIONS;
            touched.push(self.records[i].clone());
        }
        if let Some(i) = self.find(ENTER_WORD, reading, word) {
            self.windows_remember(i);
            self.records[i].weight = ENTER_WORD_PREFERRED;
            self.records[i].day = today;
            touched.push(self.records[i].clone());
        } else {
            touched.push(self.bump(ENTER_WORD, reading, word, today, ENTER_WORD_PREFERRED));
        }
        true
    }

    pub(crate) fn has_confirmed_candidate(&self, reading: &[String], word: &str) -> bool {
        self.find(ENTER_WORD, reading, word)
            .is_some_and(|i| self.records[i].weight >= ENTER_WORD_CONFIRMATIONS)
    }

    pub(crate) fn confirmed_candidates(&self, reading: &[String]) -> impl Iterator<Item = &str> {
        let records = self.index.get(&reading_key(reading)).into_iter().flatten()
            .map(|&i| &self.records[i])
            .filter(|r| r.context == ENTER_WORD && r.weight >= ENTER_WORD_CONFIRMATIONS);
        let preferred = records.clone().find(|r| r.weight == ENTER_WORD_PREFERRED).map(|r| r.word.as_str());
        preferred.into_iter().chain(records.map(|r| r.word.as_str()).filter(move |word| Some(*word) != preferred))
    }
}
