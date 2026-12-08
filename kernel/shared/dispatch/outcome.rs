use super::Pending;

pub enum Outcome<R, B, T, E> {
    Completed { result: R, buffers: B },
    Unknown(Pending<R, B, T, E>),
}
