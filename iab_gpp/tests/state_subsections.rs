use iab_gpp::sections::us_common::{Consent, OptOut};
use iab_gpp::sections::usin::UsIn;
use iab_gpp::sections::usmd::UsMd;
use iab_gpp::sections::{Section, SectionId};
use iab_gpp::v1::GPPString;

fn decode(wire: &str) -> Section {
    let parsed = GPPString::parse_str(wire).unwrap();
    let mut sections = parsed.decode_all_sections();
    assert_eq!(sections.len(), 1);
    sections.pop().unwrap().unwrap()
}

// Full strings produced and round-tripped by iabgpp-java (bff88b1) and
// iabgpp-es (fd0546e), in that order for each sale choice.
#[test]
fn sale_choices_from_reference_encoders() {
    let cases = [
        (
            SectionId::UsMd,
            [
                "DBABEYA~YBAA.AQBA",
                "DBABEYA~BQBA.QA",
                "DBABEYA~YBAA.AQCA",
                "DBABEYA~BQCA.QA",
            ],
        ),
        (
            SectionId::UsIn,
            [
                "DBABUYA~ZBAA.AQBA",
                "DBABUYA~BQBA.AAA",
                "DBABUYA~ZBAA.AQCA",
                "DBABUYA~BQCA.AAA",
            ],
        ),
        (
            SectionId::UsKy,
            [
                "DBABCYA~aBAA.AQBA",
                "DBABCYA~BQBA.AAA",
                "DBABCYA~aBAA.AQCA",
                "DBABCYA~BQCA.AAA",
            ],
        ),
        (
            SectionId::UsRi,
            [
                "DBABSYA~bBAA.AQBA",
                "DBABSYA~BQBA.AAA",
                "DBABSYA~bBAA.AQCA",
                "DBABSYA~BQCA.AAA",
            ],
        ),
    ];

    for (id, wires) in cases {
        for (wire, expected) in wires.into_iter().zip([
            OptOut::OptedOut,
            OptOut::OptedOut,
            OptOut::DidNotOptOut,
            OptOut::DidNotOptOut,
        ]) {
            let section = decode(wire);
            assert_eq!(section.id(), id);
            let sale = match section {
                Section::UsMd(s) => s.core.sale_opt_out,
                Section::UsIn(s) => s.core.sale_opt_out,
                Section::UsKy(s) => s.core.sale_opt_out,
                Section::UsRi(s) => s.core.sale_opt_out,
                other => panic!("unexpected section {other:?}"),
            };
            assert_eq!(sale, expected, "{wire}");
        }
    }
}

#[test]
fn maryland_gpc_from_reference_encoders() {
    for (wire, expected) in [
        ("DBABEYA~YBAA.AQCA", None),
        ("DBABEYA~BQCA.QA", Some(false)),
        ("DBABEYA~YBABYA.AgCQ.YA", Some(true)),
        ("DBABEYA~BgCQ.YA", Some(true)),
    ] {
        let md = GPPString::parse_str(wire)
            .unwrap()
            .decode::<UsMd>()
            .unwrap();
        assert_eq!(md.gpc, expected, "{wire}");
        if expected == Some(true) {
            assert!(!md.core.mspa_covered_transaction);
            assert_eq!(md.core.sale_opt_out, OptOut::DidNotOptOut);
            assert_eq!(md.core.targeted_advertising_opt_out, OptOut::OptedOut);
        }
    }
}

#[test]
fn sensitive_data_choices_from_reference_encoders() {
    use Consent::{Consent as Yes, NoConsent as No, NotApplicable as Na};
    // Each state declares its own type and names the health and sexuality fields separately.
    macro_rules! check_state {
        ($section:ident, $health:ident, $sexuality:ident) => {{
            assert!(!$section.core.mspa_covered_transaction);
            assert_eq!($section.core.sale_opt_out, OptOut::DidNotOptOut);
            assert_eq!($section.core.targeted_advertising_opt_out, OptOut::OptedOut);
            assert_eq!($section.core.known_child_sensitive_data_consents, No);
            let s = $section.sensitive_data_consents.unwrap();
            assert_eq!(
                [
                    s.racial_or_ethnic_origin,
                    s.religious_beliefs,
                    s.$health,
                    s.$sexuality,
                    s.citizenship_or_immigration_status,
                    s.genetic_unique_identification,
                    s.biometric_unique_identification,
                    s.precise_geolocation_data,
                ],
                [Yes, No, Na, Yes, Na, No, Yes, No]
            );
        }};
    }
    for wire in [
        "DBABUYA~ZBABYA.AgCU.khk",
        "DBABUYA~BgCU.khk",
        "DBABCYA~aBABYA.AgCU.khk",
        "DBABCYA~BgCU.khk",
        "DBABSYA~bBABYA.AgCU.khk",
        "DBABSYA~BgCU.khk",
    ] {
        match decode(wire) {
            Section::UsIn(s) => check_state!(s, health_data, sexual_orientation),
            Section::UsKy(s) => check_state!(s, health_diagnosis, sexual_orientation),
            Section::UsRi(s) => check_state!(s, health_data, sex_life_or_sexual_orientation),
            other => panic!("unexpected section {other:?}"),
        }
    }
}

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
