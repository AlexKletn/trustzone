#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApplicationNameError {
    Empty,
    TooLong,
    ContainsNul,
}
