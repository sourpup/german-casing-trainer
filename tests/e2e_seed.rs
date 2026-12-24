// TODO: add timeout in case an input is expected before the seed is grabbed in main()
#[test]
fn binary_rejects_invalid_seed() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_german-casing-trainer"))
        .env("WORD_SEED", "not-a-number")
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("WORD_SEED must be a u64"),
        "expected error message about WORD_SEED, got: {stderr}"
    );
}
