use std::collections::BTreeMap;

#[derive(Debug, Default, Clone)]
pub struct PageTitleRegistry {
    entries: BTreeMap<u64, String>,
    title_counts: BTreeMap<String, usize>,
}

impl PageTitleRegistry {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            title_counts: BTreeMap::new(),
        }
    }

    pub fn reset(&mut self) {
        self.entries.clear();
        self.title_counts.clear();
    }

    pub fn register(&mut self, page_id: u64, title: &str) {
        if page_id == 0 || title.is_empty() {
            return;
        }

        let old = self.entries.get(&page_id);
        if old.is_some_and(|old_title| old_title == title) {
            return;
        }

        if let Some(old_title) = old.cloned() {
            decrement_title_count(&mut self.title_counts, &old_title);
        }

        self.entries.insert(page_id, title.to_string());
        *self.title_counts.entry(title.to_string()).or_insert(0) += 1;
    }

    #[must_use]
    pub fn is_ambiguous(&self, title: &str) -> bool {
        self.title_count(title) > 1
    }

    #[must_use]
    pub fn title_count(&self, title: &str) -> usize {
        self.title_counts.get(title).copied().unwrap_or(0)
    }
}

fn decrement_title_count(counts: &mut BTreeMap<String, usize>, title: &str) {
    let Some(count) = counts.get_mut(title) else {
        return;
    };
    *count -= 1;
    if *count == 0 {
        counts.remove(title);
    }
}
