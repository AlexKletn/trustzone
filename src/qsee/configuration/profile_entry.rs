use core::num::NonZeroUsize;

use crate::contract::{ApplicationBinding, ApplicationId};
use crate::qsee::{ApplicationTarget, FirmwareName, ResidentName};

use super::ConfigurationError;

pub(super) fn parse(
    line: &str,
) -> Result<ApplicationBinding<ApplicationTarget>, ConfigurationError> {
    let mut fields = line.split_ascii_whitespace();
    let id = parse_uuid(fields.next().ok_or(ConfigurationError::InvalidEntry)?)?;
    let mode = fields.next().ok_or(ConfigurationError::InvalidEntry)?;
    let name = fields
        .next()
        .and_then(|value| ResidentName::new(value.as_bytes()))
        .ok_or(ConfigurationError::InvalidEntry)?;
    let target = match mode {
        "resident" => ApplicationTarget::Resident(name),
        "boot-resident" => ApplicationTarget::BootResident(name),
        "firmware" => {
            let image = fields
                .next()
                .and_then(|value| FirmwareName::new(value.as_bytes()))
                .ok_or(ConfigurationError::InvalidEntry)?;
            let limit = fields.next().ok_or(ConfigurationError::InvalidEntry)?;
            if !limit.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(ConfigurationError::InvalidEntry);
            }
            let image_limit = limit
                .parse::<NonZeroUsize>()
                .map_err(|_| ConfigurationError::InvalidEntry)?;
            ApplicationTarget::Firmware {
                name,
                image,
                image_limit,
            }
        }
        _ => return Err(ConfigurationError::InvalidEntry),
    };
    if fields.next().is_some() {
        return Err(ConfigurationError::InvalidEntry);
    }
    Ok(ApplicationBinding { id, target })
}

fn parse_uuid(value: &str) -> Result<ApplicationId, ConfigurationError> {
    let groups = [8, 4, 4, 4, 12];
    let mut fields = value.split('-');
    let mut uuid = [0; 16];
    let mut position = 0;
    for width in groups {
        let field = fields
            .next()
            .filter(|part| part.len() == width)
            .ok_or(ConfigurationError::InvalidEntry)?;
        for pair in field.as_bytes().chunks_exact(2) {
            let high = char::from(pair[0])
                .to_digit(16)
                .ok_or(ConfigurationError::InvalidEntry)?;
            let low = char::from(pair[1])
                .to_digit(16)
                .ok_or(ConfigurationError::InvalidEntry)?;
            uuid[position] = ((high << 4) | low) as u8;
            position += 1;
        }
    }
    if fields.next().is_some() {
        return Err(ConfigurationError::InvalidEntry);
    }
    ApplicationId::new(uuid).map_err(ConfigurationError::Catalog)
}
