pub enum Invocation<R> {
    Completed(R),
    Unknown(R),
}
