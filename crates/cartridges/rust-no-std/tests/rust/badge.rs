//! Behaviour of the generated `no_std` badge (model/fixtures/badge.tuml):
//! personal data is read where it is asked for, and never printed with its
//! object. Hand-written: it checks the generated crate against the model,
//! with the same scenarios as the embedded C test.
//! Run by scripts/check-embedded.sh as an integration test of the crate.

use badge_model::{Refusal, Wearer, WearerWatch};

#[test]
fn a_high_rate_alarms() {
    let mut w = Wearer::new().unwrap();
    assert_eq!(w.measure(72), Ok(()));
    assert_eq!((w.heart_rate(), w.readings()), (72, 1));
    assert_eq!(w.measure(251), Err(Refusal::OutOfRange));
    assert_eq!(w.measure(181), Ok(()));
    assert_eq!(w.watch(), WearerWatch::Alarmed);
    assert_eq!(w.measure(72), Err(Refusal::NotAllowed));
    assert_eq!(w.settle(), Ok(()));
}

#[test]
fn an_object_with_personal_data_prints_no_value() {
    let mut w = Wearer::new().unwrap();
    w.measure(173).unwrap();
    assert_eq!(format!("{w:?}"), "Wearer { .. }");
    assert!(!format!("{w:#?}").contains("173"));
}
