//! Everything that is checked about a proof, and what came out.

use super::Character;
use serde::{Deserialize, Serialize};

/// *All* of these have to pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    /// It can be read, and is about a token that the EVE SSO signs with RSA.
    Format,
    /// The GQ proof holds, against a key that the EVE SSO itself published.
    Signature,
    /// It was made for this session. Stops replay and a relay in the middle.
    Session,
    /// It was made for this role. Stops sending our own proof back to us.
    Role,
    /// The token comes from the EVE SSO.
    Issuer,
    /// The token was issued to our app. Stops other EVE apps from posing as their users.
    ClientId,
    /// The token is still valid.
    Expiry,
    /// It is the character we expect. Stops members from posing as the boss.
    Character,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckResult {
    pub check: Check,
    pub passed: bool,
    pub detail: String,
}

impl CheckResult {
    pub fn new(check: Check, passed: bool, detail: impl Into<String>) -> CheckResult {
        CheckResult { check, passed, detail: detail.into() }
    }
}

/// The outcome of checking a proof, with a line for every check, so a user can be told what is wrong.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    /// Who the proof *claims* to be from. Use [`Report::accepted`] to act on it.
    pub claimed: Option<Character>,
    pub checks: Vec<CheckResult>,
}

impl Report {
    /// The proven character, but only if every single check passed.
    pub fn accepted(&self) -> Option<&Character> {
        let all_passed = self.checks.iter().all(|check| check.passed);
        self.claimed.as_ref().filter(|_| all_passed)
    }

    pub fn unreadable(why: String) -> Report {
        Report { claimed: None, checks: vec![CheckResult::new(Check::Format, false, why)] }
    }
}
