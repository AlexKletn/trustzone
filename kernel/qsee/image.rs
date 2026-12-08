//! Prepare a continuous TA image without running a trusted environment.
//!
//! The stock kernel `__qseecom_get_fw_size` @0x7e07d8 counts the size as `.mdt` and the
//! dimensions of individual `.bNN` in a row; the layout is checked on the tablet (see para.
//! `specs/stock/fingerprint/RAZBOR.md`, section on downloading the application. This
//! verification does not establish the authenticity, right of download or ownership of the TA.

const ELF_MAGIC: &[u8; 4] = b"\x7fELF";
const ELF_CLASS_32: u8 = 1;
const ELF_CLASS_64: u8 = 2;
const ELF_LITTLE_ENDIAN: u8 = 1;
const ELF_VERSION_CURRENT: u8 = 1;
// LibQSEEComAPI.so @0x5888-0x588c: 100 or more are not allowed.
const MAX_SEGMENT_COUNT_EXCLUSIVE: usize = 100;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Metadata,
    ProgramHeaders,
    SegmentCount,
    MissingSegment,
    SegmentSize,
    ImageSize,
    DestinationSize,
}

#[derive(Clone, Copy)]
enum Class {
    Elf32,
    Elf64,
}

/// Checked only at the boundaries of the table, not yet verification of the TA signature.
pub struct Metadata<'a> {
    bytes: &'a [u8],
    class: Class,
    offset: usize,
    entry_size: usize,
    count: usize,
}

fn little<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], Error> {
    let end = offset.checked_add(N).ok_or(Error::Metadata)?;
    bytes
        .get(offset..end)
        .ok_or(Error::Metadata)?
        .try_into()
        .map_err(|_| Error::Metadata)
}

impl<'a> Metadata<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        if bytes.get(..4) != Some(ELF_MAGIC)
            || bytes.get(5) != Some(&ELF_LITTLE_ENDIAN)
            || bytes.get(6) != Some(&ELF_VERSION_CURRENT)
        {
            return Err(Error::Metadata);
        }
        let (class, offset, entry_size, count, expected_size, header_size) = match bytes.get(4) {
            Some(&ELF_CLASS_32) => (
                Class::Elf32,
                u32::from_le_bytes(little(bytes, 28)?) as u64,
                u16::from_le_bytes(little(bytes, 42)?) as usize,
                u16::from_le_bytes(little(bytes, 44)?) as usize,
                32,
                52,
            ),
            Some(&ELF_CLASS_64) => (
                Class::Elf64,
                u64::from_le_bytes(little(bytes, 32)?),
                u16::from_le_bytes(little(bytes, 54)?) as usize,
                u16::from_le_bytes(little(bytes, 56)?) as usize,
                56,
                64,
            ),
            _ => return Err(Error::Metadata),
        };
        let offset = usize::try_from(offset).map_err(|_| Error::ProgramHeaders)?;
        let table_len = entry_size.checked_mul(count).ok_or(Error::ProgramHeaders)?;
        let end = offset.checked_add(table_len).ok_or(Error::ProgramHeaders)?;
        // A security check on our parsing, not an established runoff condition.
        if entry_size != expected_size
            || count == 0
            || count >= MAX_SEGMENT_COUNT_EXCLUSIVE
            || offset < header_size
            || end > bytes.len()
        {
            return Err(Error::ProgramHeaders);
        }
        Ok(Self {
            bytes,
            class,
            offset,
            entry_size,
            count,
        })
    }

    pub fn segment_count(&self) -> usize {
        self.count
    }

    fn segment_size(&self, index: usize) -> Result<usize, Error> {
        let offset = self.offset + index * self.entry_size;
        let length = match self.class {
            Class::Elf32 => u64::from(u32::from_le_bytes(little(self.bytes, offset + 16)?)),
            Class::Elf64 => u64::from_le_bytes(little(self.bytes, offset + 32)?),
        };
        usize::try_from(length).map_err(|_| Error::SegmentSize)
    }
}

/// Lengths that are transmitted separately; the actual area may be larger.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ImageLengths {
    pub metadata: u32,
    pub image: u32,
}

/// Checks all parts and calculates the exact lengths before allocating the memory to the
/// image.
///
/// Each segment, including the empty one, must be provided: the stock kernel terminates the
/// cycle when read error `.bNN` (@0x7e0978-0x7e097c). The '`p_filesz`' size equality is an
/// additional policy of our preparation, not a fixed stock loading requirement.
pub fn measure(metadata: &Metadata<'_>, segments: &[Option<&[u8]>]) -> Result<ImageLengths, Error> {
    if segments.len() != metadata.segment_count() {
        return Err(Error::SegmentCount);
    }
    let mut image_size = metadata.bytes.len();
    for (index, segment) in segments.iter().enumerate() {
        let expected = metadata.segment_size(index)?;
        let actual = segment.ok_or(Error::MissingSegment)?.len();
        if actual != expected {
            return Err(Error::SegmentSize);
        }
        image_size = image_size.checked_add(actual).ok_or(Error::ImageSize)?;
    }
    let metadata_length = u32::try_from(metadata.bytes.len()).map_err(|_| Error::ImageSize)?;
    let image_length = u32::try_from(image_size).map_err(|_| Error::ImageSize)?;
    Ok(ImageLengths {
        metadata: metadata_length,
        image: image_length,
    })
}

/// Copies verified `.mdt` and `.bNN` in order without interruptions.
///
/// All errors are detected before the first entry in the `destination`.
pub fn assemble(
    metadata: &Metadata<'_>,
    segments: &[Option<&[u8]>],
    destination: &mut [u8],
) -> Result<ImageLengths, Error> {
    let lengths = measure(metadata, segments)?;
    if destination.len() < lengths.image as usize {
        return Err(Error::DestinationSize);
    }
    destination[..metadata.bytes.len()].copy_from_slice(metadata.bytes);
    let mut offset = metadata.bytes.len();
    for bytes in segments.iter().flatten() {
        let end = offset + bytes.len();
        destination[offset..end].copy_from_slice(bytes);
        offset = end;
    }
    Ok(lengths)
}

#[cfg(test)]
mod tests {
    use super::*;

    extern crate std;

    fn metadata64() -> [u8; 176] {
        let mut bytes = [0; 176];
        bytes[..4].copy_from_slice(ELF_MAGIC);
        bytes[4..7].copy_from_slice(&[ELF_CLASS_64, ELF_LITTLE_ENDIAN, ELF_VERSION_CURRENT]);
        bytes[32..40].copy_from_slice(&64u64.to_le_bytes());
        bytes[54..56].copy_from_slice(&56u16.to_le_bytes());
        bytes[56..58].copy_from_slice(&2u16.to_le_bytes());
        bytes[96..104].copy_from_slice(&2u64.to_le_bytes());
        bytes[152..160].copy_from_slice(&3u64.to_le_bytes());
        bytes
    }

    #[test]
    fn concatenates_metadata_and_all_segments_without_file_offsets() {
        let data = metadata64();
        let metadata = Metadata::parse(&data).unwrap();
        assert_eq!(
            measure(&metadata, &[Some(&[1, 2]), Some(&[3, 4, 5])]),
            Ok(ImageLengths {
                metadata: 176,
                image: 181
            })
        );
        let mut output = [0x77; 185];
        let lengths = assemble(&metadata, &[Some(&[1, 2]), Some(&[3, 4, 5])], &mut output).unwrap();
        assert_eq!(
            lengths,
            ImageLengths {
                metadata: 176,
                image: 181
            }
        );
        assert_eq!(&output[..176], &data);
        assert_eq!(&output[176..181], &[1, 2, 3, 4, 5]);
        assert_eq!(&output[181..], &[0x77; 4]);
    }

    #[test]
    fn measurement_rejects_missing_or_mismatched_segments_before_allocation() {
        let data = metadata64();
        let metadata = Metadata::parse(&data).unwrap();
        assert_eq!(
            measure(&metadata, &[Some(&[1, 2]), None]),
            Err(Error::MissingSegment)
        );
        assert_eq!(
            measure(&metadata, &[Some(&[1]), Some(&[3, 4, 5])]),
            Err(Error::SegmentSize)
        );
        assert_eq!(
            measure(&metadata, &[Some(&[1, 2])]),
            Err(Error::SegmentCount)
        );
    }

    #[test]
    fn refuses_missing_wrong_segments_and_short_destination_before_writing() {
        let data = metadata64();
        let metadata = Metadata::parse(&data).unwrap();
        let mut output = [0x77; 180];
        for (segments, error) in [
            ([Some(&[1, 2][..]), None], Error::MissingSegment),
            ([Some(&[1][..]), Some(&[3, 4, 5][..])], Error::SegmentSize),
            (
                [Some(&[1, 2][..]), Some(&[3, 4, 5][..])],
                Error::DestinationSize,
            ),
        ] {
            assert_eq!(assemble(&metadata, &segments, &mut output), Err(error));
            assert!(output.iter().all(|byte| *byte == 0x77));
        }
    }

    #[test]
    fn rejects_truncated_table_wrong_class_endianness_and_overflow() {
        let mut data = metadata64();
        assert!(matches!(
            Metadata::parse(&data[..175]),
            Err(Error::ProgramHeaders)
        ));
        data[32..40].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(matches!(Metadata::parse(&data), Err(Error::ProgramHeaders)));
        data[5] = 2;
        assert!(matches!(Metadata::parse(&data), Err(Error::Metadata)));
        data[5] = ELF_LITTLE_ENDIAN;
        data[4] = 3;
        assert!(matches!(Metadata::parse(&data), Err(Error::Metadata)));
    }

    #[test]
    fn rejects_wrong_segment_count_and_huge_declared_segment_without_writing() {
        let mut data = metadata64();
        let mut output = [0x77; 184];
        let metadata = Metadata::parse(&data).unwrap();
        assert_eq!(
            assemble(&metadata, &[Some(&[1, 2])], &mut output),
            Err(Error::SegmentCount)
        );
        data[96..104].copy_from_slice(&u64::MAX.to_le_bytes());
        let metadata = Metadata::parse(&data).unwrap();
        assert_eq!(
            assemble(&metadata, &[Some(&[1, 2]), Some(&[3, 4, 5])], &mut output),
            Err(Error::SegmentSize)
        );
        assert!(output.iter().all(|byte| *byte == 0x77));
    }

    #[test]
    fn parses_elf32_header_and_requires_zero_sized_segment_to_exist() {
        let mut data = [0u8; 84];
        data[..4].copy_from_slice(ELF_MAGIC);
        data[4..7].copy_from_slice(&[ELF_CLASS_32, ELF_LITTLE_ENDIAN, ELF_VERSION_CURRENT]);
        data[28..32].copy_from_slice(&52u32.to_le_bytes());
        data[42..44].copy_from_slice(&32u16.to_le_bytes());
        data[44..46].copy_from_slice(&1u16.to_le_bytes());
        let metadata = Metadata::parse(&data).unwrap();
        let mut output = [0u8; 84];
        assert_eq!(
            assemble(&metadata, &[None], &mut output),
            Err(Error::MissingSegment)
        );
        assert_eq!(
            assemble(&metadata, &[Some(&[])], &mut output).unwrap(),
            ImageLengths {
                metadata: 84,
                image: 84
            }
        );
        assert_eq!(output, data);
    }

    #[test]
    fn program_header_count_must_be_below_one_hundred() {
        let mut data = [0u8; 64 + 56 * 100];
        data[..4].copy_from_slice(ELF_MAGIC);
        data[4..7].copy_from_slice(&[ELF_CLASS_64, ELF_LITTLE_ENDIAN, ELF_VERSION_CURRENT]);
        data[32..40].copy_from_slice(&64u64.to_le_bytes());
        data[54..56].copy_from_slice(&56u16.to_le_bytes());
        data[56..58].copy_from_slice(&99u16.to_le_bytes());
        assert_eq!(Metadata::parse(&data).unwrap().segment_count(), 99);
        data[56..58].copy_from_slice(&100u16.to_le_bytes());
        assert!(matches!(Metadata::parse(&data), Err(Error::ProgramHeaders)));
    }

    #[test]
    fn rejects_program_headers_overlapping_full_elf_header() {
        let mut data = metadata64();
        data[32..40].copy_from_slice(&63u64.to_le_bytes());
        assert!(matches!(Metadata::parse(&data), Err(Error::ProgramHeaders)));

        let mut data32 = [0u8; 84];
        data32[..4].copy_from_slice(ELF_MAGIC);
        data32[4..7].copy_from_slice(&[ELF_CLASS_32, ELF_LITTLE_ENDIAN, ELF_VERSION_CURRENT]);
        data32[28..32].copy_from_slice(&51u32.to_le_bytes());
        data32[42..44].copy_from_slice(&32u16.to_le_bytes());
        data32[44..46].copy_from_slice(&1u16.to_le_bytes());
        assert!(matches!(
            Metadata::parse(&data32),
            Err(Error::ProgramHeaders)
        ));
    }

    #[test]
    #[ignore = "нужны стоковые goodixfp.mdt и goodixfp.b00–b07"]
    fn tablet_stock_image_is_assembled_from_all_firmware_segments() {
        let directory = std::env::var_os("SPINEL_FINGERPRINT_FIRMWARE_DIR")
            .expect("задайте каталог со стоковой прошивкой планшета");
        let directory = std::path::Path::new(&directory);
        let bytes = std::fs::read(directory.join("goodixfp.mdt")).unwrap();
        let metadata = Metadata::parse(&bytes).unwrap();
        assert_eq!(bytes.len(), 7464);
        assert_eq!(metadata.segment_count(), 8);
        let segments: std::vec::Vec<_> = (0..metadata.segment_count())
            .map(|index| {
                std::fs::read(directory.join(std::format!("goodixfp.b{index:02}"))).unwrap()
            })
            .collect();
        let lengths: std::vec::Vec<_> = segments.iter().map(|segment| segment.len()).collect();
        assert_eq!(
            lengths,
            [512, 6952, 4372072, 190, 3114068, 1240, 336, 152432]
        );
        let parts: std::vec::Vec<_> = segments
            .iter()
            .map(|segment| Some(segment.as_slice()))
            .collect();
        let measured = measure(&metadata, &parts).unwrap();
        assert_eq!(
            measured,
            ImageLengths {
                metadata: 7464,
                image: 7655266
            }
        );
        let mut output = std::vec![0; measured.image as usize];
        assert_eq!(assemble(&metadata, &parts, &mut output), Ok(measured));
        assert_eq!(&output[..bytes.len()], bytes);
        let mut offset = bytes.len();
        for segment in &segments {
            assert_eq!(&output[offset..offset + segment.len()], segment);
            offset += segment.len();
        }
        assert_eq!(offset, output.len());
    }
}
