use crate::core::{
    DataRead, GenericRange, read_array_of_optimized_fibonacci_ranges,
    read_optimized_fibonacci_range, read_remaining_bits, remaining_bits,
};
use crate::sections::{IdSet, SectionDecodeError};
use bitstream_io::{BitRead, FromBitStream};
use iab_gpp_derive::{FromBitStream, GPPSection};
use num_derive::FromPrimitive;
use num_traits::FromPrimitive;
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

#[derive(Debug, Eq, PartialEq, GPPSection)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[non_exhaustive]
#[gpp(with_optional_segments)]
pub struct TcfCaV1 {
    pub core: Core,
    #[gpp(optional_segment_type = 1, parse_with = parse_disclosed_vendors)]
    pub disclosed_vendors: Option<IdSet>,
    #[gpp(optional_segment_type = 3)]
    pub publisher_purposes: Option<PublisherPurposes>,
}

#[derive(Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[non_exhaustive]
pub struct Core {
    pub created: u64,
    pub last_updated: u64,
    pub cmp_id: u16,
    pub cmp_version: u16,
    pub consent_screen: u8,
    pub consent_language: String,
    pub vendor_list_version: u16,
    pub policy_version: u8,
    pub use_non_standard_stacks: bool,
    pub special_feature_express_consents: IdSet,
    pub purpose_express_consents: IdSet,
    pub purpose_implied_consents: IdSet,
    pub vendor_express_consents: IdSet,
    pub vendor_implied_consents: IdSet,
    /// Introduced in TCF CA v1.1
    pub pub_restrictions: Vec<PublisherRestriction>,
}

/// Fixed-layout fields at the start of the core segment.
#[derive(FromBitStream)]
#[gpp(section_version = 1)]
struct CoreHead {
    #[gpp(datetime_as_unix_timestamp)]
    pub created: u64,
    #[gpp(datetime_as_unix_timestamp)]
    pub last_updated: u64,
    pub cmp_id: u16,
    pub cmp_version: u16,
    pub consent_screen: u8,
    #[gpp(string(2))]
    pub consent_language: String,
    pub vendor_list_version: u16,
    pub policy_version: u8,
    pub use_non_standard_stacks: bool,
    #[gpp(fixed_bitfield(12))]
    pub special_feature_express_consents: IdSet,
    #[gpp(fixed_bitfield(24))]
    pub purpose_express_consents: IdSet,
    #[gpp(fixed_bitfield(24))]
    pub purpose_implied_consents: IdSet,
}

impl FromBitStream for Core {
    type Error = SectionDecodeError;

    fn from_reader<R: BitRead + ?Sized>(r: &mut R) -> Result<Self, Self::Error> {
        let head: CoreHead = r.parse()?;

        // Vendor consents and publisher restrictions use Fibonacci-coded optimized ranges,
        // but strings produced by older versions of the reference implementations use
        // fixed-integer ranges instead. Telling them apart requires backtracking,
        // so the rest of the segment is read into a seekable buffer.
        let mut r = read_remaining_bits(r)?;
        let vendor_express_consents = read_optimized_fibonacci_range(&mut r)?;
        let vendor_implied_consents = read_optimized_fibonacci_range(&mut r)?;
        // Publisher restrictions were introduced in v1.1, so they are absent from v1.0 strings,
        // which end with at most a few padding bits, too few to hold the 12-bit array length.
        let pub_restrictions = if remaining_bits(&mut r)? < 12 {
            vec![]
        } else {
            read_array_of_optimized_fibonacci_ranges(&mut r, 6, 2)?
                .into_iter()
                .map(PublisherRestriction::from)
                .collect()
        };

        Ok(Self {
            created: head.created,
            last_updated: head.last_updated,
            cmp_id: head.cmp_id,
            cmp_version: head.cmp_version,
            consent_screen: head.consent_screen,
            consent_language: head.consent_language,
            vendor_list_version: head.vendor_list_version,
            policy_version: head.policy_version,
            use_non_standard_stacks: head.use_non_standard_stacks,
            special_feature_express_consents: head.special_feature_express_consents,
            purpose_express_consents: head.purpose_express_consents,
            purpose_implied_consents: head.purpose_implied_consents,
            vendor_express_consents,
            vendor_implied_consents,
            pub_restrictions,
        })
    }
}

/// Parses the disclosed vendors sub-section, which consumes the rest of the segment.
fn parse_disclosed_vendors<R: BitRead + ?Sized>(r: &mut R) -> Result<IdSet, SectionDecodeError> {
    let mut r = read_remaining_bits(r)?;
    Ok(read_optimized_fibonacci_range(&mut r)?)
}

#[derive(Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct PublisherRestriction {
    pub purpose_id: u8,
    pub restriction_type: RestrictionType,
    pub restricted_vendor_ids: IdSet,
}

impl From<GenericRange<u8, u8>> for PublisherRestriction {
    fn from(r: GenericRange<u8, u8>) -> Self {
        Self {
            purpose_id: r.key,
            restriction_type: RestrictionType::from_u8(r.range_type)
                .unwrap_or(RestrictionType::Undefined),
            restricted_vendor_ids: r.ids,
        }
    }
}

#[derive(Debug, Eq, PartialEq, FromPrimitive)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum RestrictionType {
    NotAllowed = 0,
    RequireExpressConsent = 1,
    RequireImpliedConsent = 2,
    Undefined = 3,
}

#[derive(Debug, Eq, PartialEq, FromBitStream)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[non_exhaustive]
pub struct PublisherPurposes {
    #[gpp(fixed_bitfield(24))]
    pub purpose_express_consents: IdSet,
    #[gpp(fixed_bitfield(24))]
    pub purpose_implied_consents: IdSet,
    #[gpp(fixed_bitfield(n as usize), where(n = unsigned_var(6)))]
    pub custom_purpose_express_consents: IdSet,
    #[gpp(fixed_bitfield(n as usize))]
    pub custom_purpose_implied_consents: IdSet,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;
    use test_case::test_case;

    #[test_case("BPX" => matches SectionDecodeError::Read { .. } ; "decode error")]
    #[test_case("" => matches SectionDecodeError::Read { .. } ; "empty string")]
    fn error(s: &str) -> SectionDecodeError {
        TcfCaV1::from_str(s).unwrap_err()
    }
}
