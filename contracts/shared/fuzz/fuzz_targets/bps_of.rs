#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use shared::{bps_of, BPS_DENOMINATOR};

#[derive(Arbitrary, Debug)]
struct BpsInput {
    amount: i128,
    bps: u32,
}

fuzz_target!(|input: BpsInput| {
    let result = bps_of(input.amount, input.bps);
    if input.bps > BPS_DENOMINATOR {
        assert!(result.is_none());
        return;
    }

    if let Some(fee) = result {
        assert!(fee >= 0, "fee must never be negative");
        if input.amount <= 0 {
            assert_eq!(fee, 0);
        } else {
            assert!(fee <= input.amount, "fee must never exceed amount");
            let denom = BPS_DENOMINATOR as u128;
            let expected = (input.amount as u128) * (input.bps as u128);
            let actual = (fee as u128) * denom;
            assert!(
                actual.abs_diff(expected) <= denom / 2,
                "fee * BPS_DENOMINATOR diverged from amount * bps"
            );
        }
    }
});
