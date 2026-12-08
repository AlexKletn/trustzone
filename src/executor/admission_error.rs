#[derive(Debug)]
pub(crate) enum AdmissionError {
    LeaseUnavailable,
    Lifecycle(crate::lifecycle::Error),
}
