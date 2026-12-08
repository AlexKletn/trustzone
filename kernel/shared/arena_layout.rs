#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ArenaLayout {
    pub(crate) request: usize,
    pub(crate) response: usize,
    pub(crate) body: usize,
}

impl ArenaLayout {
    pub(crate) fn pool_size(self, page: usize) -> Option<usize> {
        if !page.is_power_of_two() { return None; }
        [self.request, self.response, self.body].into_iter().try_fold(0usize, |total, size| {
            if size == 0 { return None; }
            let rounded = size.checked_add(page - 1)? & !(page - 1);
            total.checked_add(rounded)
        })
    }
}

#[cfg(test)]
#[path = "arena_layout.tests.rs"]
mod tests;
