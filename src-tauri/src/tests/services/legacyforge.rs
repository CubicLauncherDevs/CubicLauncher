use super::*;

#[test]
fn certificate_override_applies_to_legacy_launchwrapper_forge() {
    for version in [
        "1.6.1-forge-8.9.0.775",
        "1.6.3-forge-9.11.0.878",
        "1.6.4-forge-9.11.1.965",
        "1.7.2-forge-10.12.2.1161-mc172",
        "1.7.10-forge-10.13.4.1614-1.7.10",
    ] {
        assert!(needs_certificate_override(version), "{version}");
    }
}

#[test]
fn certificate_override_skips_pre_1_6_and_modern_forge() {
    for version in [
        "1.1-forge-1.3.4.29",
        "1.3.1-forge-1.3.2-4.0.0.187",
        "1.5.2-forge-7.8.1.738",
        "1.8.9-forge-11.15.1.2318",
        "1.20.1-forge-47.2.0",
        "1.6.3",
    ] {
        assert!(!needs_certificate_override(version), "{version}");
    }
}
