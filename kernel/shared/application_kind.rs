#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ApplicationKind {
    bytes: [u8; Self::MAX_LENGTH],
    length: u8,
}

#[path = "application_name_error.rs"]
mod application_name_error;
pub use application_name_error::ApplicationNameError;

impl ApplicationKind {
    pub const MAX_LENGTH: usize = 63;

    pub const fn named(name: &'static str) -> Self {
        match Self::from_bytes(name.as_bytes()) {
            Ok(name) => name,
            Err(_) => panic!("invalid static TA name"),
        }
    }

    pub const fn from_bytes(name: &[u8]) -> Result<Self, ApplicationNameError> {
        if name.is_empty() { return Err(ApplicationNameError::Empty); }
        if name.len() > Self::MAX_LENGTH { return Err(ApplicationNameError::TooLong); }
        let mut bytes = [0; Self::MAX_LENGTH];
        let mut index = 0;
        while index < name.len() {
            if name[index] == 0 { return Err(ApplicationNameError::ContainsNul); }
            bytes[index] = name[index];
            index += 1;
        }
        Ok(Self { bytes, length: name.len() as u8 })
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length as usize]
    }
}

#[cfg(test)]
#[path = "application_kind.tests.rs"]
mod tests;
