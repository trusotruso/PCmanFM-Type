use std::time::{Duration, Instant};

/// Windows Explorer-style type-ahead jump state machine.
///
/// Printable keys typed in a focused file pane never initiate search:
/// - Pressing a single key repeatedly cycles forward through matching items (wrapping around).
/// - Typing multiple keys quickly (within `reset_window`) matches the accumulated prefix.
/// - If a multi-character prefix matches nothing, falls back to jumping by the newest key alone.
#[derive(Debug, Clone)]
pub struct TypeAheadState {
    prefix: String,
    last_key_at: Option<Instant>,
    reset_window: Duration,
}

impl Default for TypeAheadState {
    fn default() -> Self {
        Self::new(Duration::from_millis(800))
    }
}

impl TypeAheadState {
    pub fn new(reset_window: Duration) -> Self {
        Self {
            prefix: String::new(),
            last_key_at: None,
            reset_window,
        }
    }

    pub fn active_prefix(&self) -> &str {
        &self.prefix
    }

    pub fn clear(&mut self) {
        self.prefix.clear();
        self.last_key_at = None;
    }

    pub fn handle_key(
        &mut self,
        ch: char,
        names: &[String],
        current_index: Option<usize>,
        now: Instant,
    ) -> Option<usize> {
        if names.is_empty() {
            return None;
        }

        let needle = ch.to_lowercase().to_string();
        let expired = self
            .last_key_at
            .map(|t| now.duration_since(t) > self.reset_window)
            .unwrap_or(true);

        let is_repeat_single = !expired && self.prefix == needle && needle.chars().count() == 1;

        if expired || is_repeat_single {
            self.prefix = needle.clone();
        } else {
            self.prefix.push_str(&needle);
        }
        self.last_key_at = Some(now);

        if is_repeat_single {
            let start = current_index.map(|i| (i + 1) % names.len()).unwrap_or(0);
            return find_wrap(names, &needle, start);
        }

        if let Some(idx) = find_wrap(names, &self.prefix, 0) {
            return Some(idx);
        }

        // Fall back to starting fresh with the newest key alone
        if self.prefix.chars().count() > 1 {
            self.prefix = needle.clone();
            let start = current_index.map(|i| (i + 1) % names.len()).unwrap_or(0);
            let hit = find_wrap(names, &needle, start);
            if hit.is_none() {
                self.prefix.clear();
            }
            return hit;
        }

        self.prefix.clear();
        None
    }
}

fn find_wrap(names: &[String], prefix: &str, start: usize) -> Option<usize> {
    let total = names.len();
    for offset in 0..total {
        let idx = (start + offset) % total;
        if names[idx].to_lowercase().starts_with(prefix) {
            return Some(idx);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_names() -> Vec<String> {
        vec![
            "Desktop".into(),
            "Documents".into(),
            "Downloads".into(),
            "Music".into(),
            "Pictures".into(),
            "README.md".into(),
        ]
    }

    #[test]
    fn repeats_single_key_to_cycle() {
        let mut ta = TypeAheadState::default();
        let names = sample_names();
        let t0 = Instant::now();

        let first = ta.handle_key('d', &names, None, t0);
        assert_eq!(first, Some(0));

        let second = ta.handle_key('d', &names, first, t0 + Duration::from_millis(200));
        assert_eq!(second, Some(1));

        let third = ta.handle_key('d', &names, second, t0 + Duration::from_millis(400));
        assert_eq!(third, Some(2));

        let wrap = ta.handle_key('d', &names, third, t0 + Duration::from_millis(600));
        assert_eq!(wrap, Some(0));
    }

    #[test]
    fn matches_multi_char_prefix_before_timeout() {
        let mut ta = TypeAheadState::default();
        let names = sample_names();
        let t0 = Instant::now();

        assert_eq!(ta.handle_key('d', &names, None, t0), Some(0));
        assert_eq!(
            ta.handle_key('o', &names, Some(0), t0 + Duration::from_millis(120)),
            Some(1)
        );
        assert_eq!(
            ta.handle_key('w', &names, Some(1), t0 + Duration::from_millis(240)),
            Some(2)
        );
    }

    #[test]
    fn resets_prefix_after_timeout() {
        let mut ta = TypeAheadState::default();
        let names = sample_names();
        let t0 = Instant::now();

        assert_eq!(ta.handle_key('d', &names, None, t0), Some(0));
        assert_eq!(
            ta.handle_key('r', &names, Some(0), t0 + Duration::from_millis(1000)),
            Some(5)
        );
        assert_eq!(ta.active_prefix(), "r");
    }
}
