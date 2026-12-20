//! `qed ir lower` (step 49, for ink): the model as the gate reads it, with
//! measures with decimals in counts of their resolution.

use std::process::Command;

#[test]
fn a_decimal_beside_a_measure_is_a_count_of_its_resolution() {
    let dir = std::env::temp_dir().join(format!("qed-ir-lower-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let model = dir.join("room.tuml");
    std::fs::write(
        &model,
        "Model School, version 1.\n\nA Classroom has:\n  - floor: measure in square metres with 2 decimals from 0 to 500\n\nRule \"big enough\" for a Classroom:\n  the floor is at least 9.5.\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(["ir", "lower", model.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ir: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let floor = &ir["classes"][0]["attrs"][0];
    assert_eq!(floor["range"]["max"], 50000);
    assert_eq!(floor["unit"]["denominator"], 100);
    // 9.5 square metres is 950 hundredths.
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("\"value\": 950"), "{text}");
    assert!(!text.contains("DecimalLit"), "{text}");
}
