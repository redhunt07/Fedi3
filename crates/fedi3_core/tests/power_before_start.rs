/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! In a file of its own, because the power profile belongs to the whole process.

use fedi3_core::ffi::fedi3_core_set_power_mode;
use fedi3_core::power;

#[test]
fn a_profile_can_be_chosen_before_the_core_starts() {
    assert!(power::is_foreground());
    assert_eq!(
        fedi3_core_set_power_mode(0, u32::from(power::BACKGROUND)),
        0
    );
    assert!(!power::is_foreground());
    assert_eq!(fedi3_core_set_power_mode(0, 9), 2);
    assert_eq!(
        fedi3_core_set_power_mode(987_654, u32::from(power::FOREGROUND)),
        1,
        "a core that is not there"
    );
    assert!(!power::is_foreground());
}
