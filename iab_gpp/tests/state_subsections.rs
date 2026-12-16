use iab_gpp::sections::usin::UsIn;
use iab_gpp::sections::usmd::UsMd;

// Full strings from iabgpp-java (bff88b1) and iabgpp-es (fd0546e) are
// covered by the *_java_* and *_es_* fixtures in tests/data.
#[test]
fn rejects_incomplete_or_inconsistent_subsections() {
    for section in [
        "YBA.AQCA",       // incomplete state header
        "ZBAA.AQCA",      // Indiana header
        "YCAA.AQCA",      // unsupported section version
        "YBABYA.AgCQ",    // listed GPC is missing
        "YBAA.AgCQ.YA",   // unlisted GPC
        "YBABYA.AgCQ.AA", // inconsistent GPC type
        "BgCQ.YA.YA",     // two positional subsections
    ] {
        assert!(section.parse::<UsMd>().is_err(), "{section}");
    }

    // Indiana carries eight two-bit consents in this subsection.
    for section in ["ZBABYA.AgCU.kh", "BgCU.kh"] {
        assert!(section.parse::<UsIn>().is_err(), "{section}");
    }
}

#[test]
fn state_padding_matches_both_reference_and_sextet_encodings() {
    for section in ["YBABY.AgCQ.Y", "YBABYA.AgCQ.YA"] {
        assert_eq!(section.parse::<UsMd>().unwrap().gpc, Some(true));
    }
    for section in [
        "YBAAA.AQCA",     // surplus header sextet
        "YBABZ.AgCQ.Y",   // nonzero header padding
        "YBAA.AQCB",      // nonzero Maryland core padding
        "YBABY.AgCQ.Z",   // nonzero GPC padding
        "YBABY.AgCQ.YAA", // surplus GPC sextet
        "BgCQ.YB",        // nonzero core-first GPC padding
    ] {
        assert!(section.parse::<UsMd>().is_err(), "{section}");
    }
    for section in ["ZBABYA.AgCU.khl", "ZBABYA.AgCU.khkA"] {
        assert!(section.parse::<UsIn>().is_err(), "{section}");
    }
}
