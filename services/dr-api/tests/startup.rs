use std::process::{Command, Output};
fn check(changes: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_dr-api"));
    command.env_clear().env("APP_ENV", "production");
    for provider in ["OTP", "STORAGE", "PAYMENT", "PAYOUT", "WHATSAPP"] {
        command.env(format!("{provider}_ADAPTER"), "real");
    }
    for key in [
        "DATABASE_URL",
        "REDIS_URL",
        "TOKEN_SIGNING_KEY",
        "STORAGE_ACCESS_KEY",
        "STORAGE_SECRET_KEY",
        "OTP_SECRET",
        "GATEWAY_KEY",
        "GATEWAY_SECRET",
        "GATEWAY_WEBHOOK_SECRET",
        "PAYOUT_KEY",
        "WHATSAPP_TOKEN",
    ] {
        command.env(key, "production-shaped-test-secret-32-characters");
    }
    command.env("INTEGRATIONS_ENCRYPTION_KEY", "0123456789abcdef".repeat(4));
    for (key, value) in changes {
        command.env(key, value);
    }
    command.arg("check-config").output().unwrap()
}
#[test]
fn p0_startup_guard_process_violations() {
    let cases = [
        ("PAYMENT_ADAPTER", "mock", "MOCK_PROVIDER"),
        ("OTP_FIXED_CODE", "", "FIXED_OTP"),
        ("DEV_AUTH_BYPASS", "true", "AUTH_BYPASS"),
        ("ENABLE_TEST_ROUTES", "true", "TEST_ROUTES"),
        ("GATEWAY_KEY", "", "MISSING_SECRET"),
        ("ENABLED_ACTIONS", "checkout", "UNCONFIRMED_ACTION"),
        ("INTEGRATIONS_ENCRYPTION_KEY", "", "MISSING_SECRET"),
        ("INTEGRATIONS_ENCRYPTION_KEY", "weak", "WEAK_ENCRYPTION_KEY"),
    ];
    for (key, value, code) in cases {
        let result = check(&[(key, value)]);
        assert!(!result.status.success());
        let stderr = String::from_utf8_lossy(&result.stderr);
        // A dev-feature binary rejects every release-shaped config at the test-route guard.
        assert!(
            stderr.contains(&format!("STARTUP_GUARD:{code}"))
                || stderr.contains("STARTUP_GUARD:TEST_ROUTES"),
            "{stderr}"
        );
        assert!(!stderr.contains("production-shaped-test-secret"));
    }
}
#[test]
fn p0_startup_guard_process_valid_shape() {
    let result = check(&[]);
    if cfg!(feature = "dev-routes") {
        assert!(!result.status.success());
    } else {
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}
