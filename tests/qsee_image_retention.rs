#[path = "../src/qsee/image_retention.rs"]
mod image_retention;

use std::cell::RefCell;

struct DropStep<'a>(&'static str, &'a RefCell<Vec<&'static str>>);

impl Drop for DropStep<'_> {
    fn drop(&mut self) {
        self.1.borrow_mut().push(self.0);
    }
}

#[test]
fn image_drops_before_the_lease_allows_device_teardown() {
    let steps = RefCell::new(Vec::new());
    let owner = image_retention::ImageRetention::new(
        DropStep("release DMA", &steps),
        DropStep("allow teardown", &steps),
    );
    assert_eq!(owner.mapping().0, "release DMA");
    drop(owner);
    assert_eq!(*steps.borrow(), ["release DMA", "allow teardown"]);
}
