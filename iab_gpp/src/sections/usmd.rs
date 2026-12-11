use crate::sections::us_common::{
    Consent, MspaMode, Notice, OptOut, parse_mspa_covered_transaction,
};
use iab_gpp_derive::{FromBitStream, GPPSection};
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

#[derive(Debug, Eq, PartialEq, GPPSection)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[non_exhaustive]
#[gpp(with_header)]
pub struct UsMd {
    pub core: Core,
    #[gpp(optional_segment_type = 1, parse_with = parse_gpc)]
    pub gpc: Option<bool>,
}

#[derive(Debug, Eq, PartialEq, FromBitStream)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[non_exhaustive]
pub struct Core {
    pub mspa_version: u8,
    #[gpp(parse_with = parse_mspa_covered_transaction)]
    pub mspa_covered_transaction: bool,
    pub mspa_mode: MspaMode,
    pub processing_notice: Notice,
    pub sale_opt_out_notice: Notice,
    pub targeted_advertising_opt_out_notice: Notice,
    pub sale_opt_out: OptOut,
    pub targeted_advertising_opt_out: OptOut,
    pub additional_data_processing_consent: Consent,
}

// The Maryland GPC payload repeats its subsection ID before the signal bit.
fn parse_gpc<R: bitstream_io::BitRead + ?Sized>(
    r: &mut R,
) -> Result<bool, super::SectionDecodeError> {
    let found = r.read_unsigned::<2, u8>()?;
    if found != 1 {
        return Err(super::SectionDecodeError::SubSectionMismatch { expected: 1, found });
    }
    Ok(r.read_bit()?)
}
