use crate::sections::us_common::{
    Consent, MspaMode, Notice, OptOut, parse_gpc_sub_section, parse_mspa_covered_transaction,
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
    #[gpp(optional_segment_type = 1, parse_with = parse_gpc_sub_section)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sections::SectionDecodeError;
    use std::str::FromStr;
    use test_case::test_case;

    #[test_case("YBAA.AAAA" => matches SectionDecodeError::InvalidFieldValue { .. } ; "invalid mspa covered transaction")]
    #[test_case("YBABYA.BVVU.oA" => matches SectionDecodeError::SubSectionMismatch { expected: 1, found: 2 } ; "invalid gpc subsection type")]
    fn error(s: &str) -> SectionDecodeError {
        UsMd::from_str(s).unwrap_err()
    }
}
